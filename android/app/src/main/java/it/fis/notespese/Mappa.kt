package it.fis.notespese

import android.annotation.SuppressLint
import android.content.Context
import android.location.Geocoder
import com.google.android.gms.location.LocationServices
import com.google.android.gms.location.Priority
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.tasks.await
import kotlinx.coroutines.withContext
import kotlinx.coroutines.async
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.util.Locale

/** Un punto sulla mappa. */
data class Punto(val lat: Double, val lon: Double)

/** Indirizzo trovato sulla mappa: nome (via, luogo), dove (città, paese), punto. */
data class Indirizzo(val nome: String, val dove: String, val punto: Punto, val tipo: String = "") {
    val completo get() = if (dove.isBlank()) nome else "$nome, $dove"
}

/** Tipo del luogo in italiano (dai tag di OpenStreetMap), vuoto se non serve. */
private fun tipoLuogo(chiave: String, valore: String): String = when (valore) {
    "hotel", "guest_house", "motel", "hostel" -> "Hotel"
    "aerodrome", "terminal" -> "Aeroporto"
    "station", "halt" -> "Stazione"
    "restaurant" -> "Ristorante"
    "cafe", "bar", "pub" -> "Bar"
    "fuel" -> "Distributore"
    "parking" -> "Parcheggio"
    "industrial" -> "Zona industriale"
    "company", "office" -> "Azienda"
    "city", "town", "village", "suburb" -> "Località"
    else -> if (chiave == "highway" || chiave == "place" && valore == "house") "Via" else ""
}

/**
 * Km suggeriti con OpenStreetMap (come sul PC): Nominatim trova i luoghi,
 * OSRM calcola la strada. È solo una proposta: i km si possono cambiare.
 */
object Mappa {
    private fun scarica(indirizzo: String, attesa: Int = 10_000): String {
        val c = URL(indirizzo).openConnection() as HttpURLConnection
        c.setRequestProperty("User-Agent", "NoteSpeseFIS/0.5 (app aziendale FIS Impianti)")
        c.connectTimeout = attesa
        c.readTimeout = attesa * 2
        return c.inputStream.bufferedReader().use { it.readText() }
    }

    /** Dove si trova un luogo scritto a parole. */
    suspend fun trova(testo: String): Punto = withContext(Dispatchers.IO) {
        val q = URLEncoder.encode(testo.trim(), "UTF-8")
        val a = JSONArray(scarica("https://nominatim.openstreetmap.org/search?format=json&limit=1&q=$q"))
        if (a.length() == 0) error("«${testo.trim()}» non trovato sulla mappa")
        val o = a.getJSONObject(0)
        Punto(o.getString("lat").toDouble(), o.getString("lon").toDouble())
    }

    /** Km di strada (percorso in auto più veloce), arrotondati. */
    suspend fun km(da: Punto, a: Punto): Int = withContext(Dispatchers.IO) {
        val u = String.format(Locale.US, "https://router.project-osrm.org/route/v1/driving/%.6f,%.6f;%.6f,%.6f?overview=false", da.lon, da.lat, a.lon, a.lat)
        val r = JSONObject(scarica(u)).optJSONArray("routes")
        if (r == null || r.length() == 0) error("strada non trovata")
        Math.round(r.getJSONObject(0).getDouble("distance") / 1000.0).toInt()
    }

    /** Ultima posizione nota (senza chiederla di nuovo): serve a proporre prima i luoghi vicini. */
    @SuppressLint("MissingPermission")
    private suspend fun vicino(c: Context): Punto? = runCatching {
        kotlinx.coroutines.withTimeoutOrNull(1_500) {
            LocationServices.getFusedLocationProviderClient(c).lastLocation.await()?.let { Punto(it.latitude, it.longitude) }
        }
    }.getOrNull()

    /** Luoghi dal servizio di indirizzi del telefono (Google): veloce. */
    suspend fun cercaGoogle(c: Context, testo: String): List<Indirizzo> = withContext(Dispatchers.IO) {
        runCatching {
            @Suppress("DEPRECATION")
            Geocoder(c, Locale.getDefault()).getFromLocationName(testo.trim(), 5).orEmpty().mapNotNull { a ->
                val linea = a.getAddressLine(0) ?: return@mapNotNull null
                val (via, resto) = linea.split(",", limit = 2).let { it[0].trim() to it.getOrElse(1) { "" }.trim() }
                // il nome del luogo, se Google lo dà (non il solo numero civico)
                val nome = a.featureName?.takeIf { f -> f.isNotBlank() && f != a.subThoroughfare && !linea.startsWith(f) }
                if (nome != null) Indirizzo(nome, linea, Punto(a.latitude, a.longitude)) else Indirizzo(via, resto, Punto(a.latitude, a.longitude))
            }
        }.getOrDefault(emptyList())
    }

    /** Luoghi da OpenStreetMap (Photon): conosce i nomi (hotel, aziende…), prima quelli vicini. */
    suspend fun cercaOsm(c: Context, testo: String): List<Indirizzo> = withContext(Dispatchers.IO) {
        runCatching {
            val qui = vicino(c)
            val q = URLEncoder.encode(testo.trim(), "UTF-8")
            val bias = qui?.let { String.format(Locale.US, "&lat=%.4f&lon=%.4f", it.lat, it.lon) } ?: ""
            val f = JSONObject(scarica("https://photon.komoot.io/api/?limit=6&q=$q$bias", attesa = 4_000)).getJSONArray("features")
            (0 until f.length()).map { i ->
                val o = f.getJSONObject(i)
                val p = o.getJSONObject("properties")
                val xy = o.getJSONObject("geometry").getJSONArray("coordinates")
                val via = listOf(p.optString("street"), p.optString("housenumber")).filter { it.isNotBlank() }.joinToString(" ")
                val nome = p.optString("name").ifBlank { via }
                val luogo = p.optString("city").ifBlank { p.optString("county") }
                val dove = listOf(if (nome == via) "" else via, listOf(p.optString("postcode"), luogo).filter { it.isNotBlank() }.joinToString(" "), p.optString("country"))
                    .filter { it.isNotBlank() }.joinToString(", ")
                Indirizzo(nome, dove, Punto(xy.getDouble(1), xy.getDouble(0)), tipoLuogo(p.optString("osm_key"), p.optString("osm_value")))
            }.filter { it.nome.isNotBlank() }
        }.getOrDefault(emptyList())
    }

    /** Unisce le due ricerche: prima i luoghi con il nome, senza doppioni (50 m). */
    fun unisci(osm: List<Indirizzo>, google: List<Indirizzo>): List<Indirizzo> {
        val tutti = mutableListOf<Indirizzo>()
        for (x in osm + google) {
            if (tutti.none { Math.abs(it.punto.lat - x.punto.lat) < 0.0005 && Math.abs(it.punto.lon - x.punto.lon) < 0.0005 }) tutti.add(x)
        }
        return tutti.take(6)
    }

    /** Le due ricerche insieme (per chi non mostra i risultati man mano). */
    suspend fun cerca(c: Context, testo: String): List<Indirizzo> = kotlinx.coroutines.coroutineScope {
        if (testo.trim().length < 3) return@coroutineScope emptyList()
        val g = async { cercaGoogle(c, testo) }
        val o = async { cercaOsm(c, testo) }
        unisci(o.await(), g.await())
    }

    /** Il luogo in un punto toccato sulla mappa: nome (se c'è) e indirizzo. */
    suspend fun luogo(c: Context, p: Punto): Indirizzo = withContext(Dispatchers.IO) {
        runCatching {
            val o = JSONObject(scarica(String.format(Locale.US, "https://nominatim.openstreetmap.org/reverse?format=json&zoom=18&namedetails=1&accept-language=it&lat=%.6f&lon=%.6f", p.lat, p.lon)))
            val a = o.optJSONObject("address") ?: JSONObject()
            val via = listOf(a.optString("road"), a.optString("house_number")).filter { it.isNotBlank() }.joinToString(" ")
            val citta = listOf("city", "town", "village", "suburb").map { a.optString(it) }.firstOrNull { it.isNotBlank() } ?: ""
            val nome = o.optString("name").ifBlank { via.ifBlank { citta } }
            val dove = listOf(if (nome == via) "" else via, listOf(a.optString("postcode"), citta).filter { it.isNotBlank() }.joinToString(" "), a.optString("country"))
                .filter { it.isNotBlank() && it != nome }.joinToString(", ")
            Indirizzo(nome, dove, p, tipoLuogo(o.optString("class"), o.optString("type")))
        }.getOrElse { Indirizzo(indirizzo(c, p), "", p) }
    }

    /** Posizione attuale (serve il permesso di posizione). */
    @SuppressLint("MissingPermission")
    suspend fun qui(c: Context): Punto {
        val l = LocationServices.getFusedLocationProviderClient(c).getCurrentLocation(Priority.PRIORITY_HIGH_ACCURACY, null).await()
            ?: error("posizione non disponibile: accendi la localizzazione")
        return Punto(l.latitude, l.longitude)
    }

    /** Indirizzo leggibile di un punto («Via Kennedy 5, Triuggio»). */
    suspend fun indirizzo(c: Context, p: Punto): String = withContext(Dispatchers.IO) {
        val daGeocoder = runCatching {
            @Suppress("DEPRECATION")
            Geocoder(c, Locale.getDefault()).getFromLocation(p.lat, p.lon, 1)?.firstOrNull()?.let { a ->
                listOfNotNull(
                    listOfNotNull(a.thoroughfare, a.subThoroughfare).joinToString(" ").ifBlank { null },
                    a.locality ?: a.subAdminArea,
                ).joinToString(", ")
            }
        }.getOrNull()
        daGeocoder?.ifBlank { null } ?: runCatching {
            val o = JSONObject(scarica(String.format(Locale.US, "https://nominatim.openstreetmap.org/reverse?format=json&zoom=18&lat=%.6f&lon=%.6f", p.lat, p.lon)))
            o.optString("display_name").split(",").take(3).joinToString(",").trim()
        }.getOrDefault(String.format(Locale.US, "%.5f, %.5f", p.lat, p.lon))
    }
}
