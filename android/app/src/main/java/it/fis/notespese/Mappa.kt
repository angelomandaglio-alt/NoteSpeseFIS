package it.fis.notespese

import android.annotation.SuppressLint
import android.content.Context
import android.location.Geocoder
import com.google.android.gms.location.LocationServices
import com.google.android.gms.location.Priority
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.tasks.await
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.util.Locale

/** Un punto sulla mappa. */
data class Punto(val lat: Double, val lon: Double)

/** Indirizzo trovato sulla mappa: nome (via, luogo), dove (città, paese), punto. */
data class Indirizzo(val nome: String, val dove: String, val punto: Punto) {
    val completo get() = if (dove.isBlank()) nome else "$nome, $dove"
}

/**
 * Km suggeriti con OpenStreetMap (come sul PC): Nominatim trova i luoghi,
 * OSRM calcola la strada. È solo una proposta: i km si possono cambiare.
 */
object Mappa {
    private fun scarica(indirizzo: String): String {
        val c = URL(indirizzo).openConnection() as HttpURLConnection
        c.setRequestProperty("User-Agent", "NoteSpeseFIS/0.4 (app aziendale FIS Impianti)")
        c.connectTimeout = 10_000
        c.readTimeout = 20_000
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

    /**
     * Indirizzi che corrispondono al testo scritto (al massimo 5): prima il
     * servizio di indirizzi del telefono (Google), poi OpenStreetMap (Photon).
     */
    suspend fun cerca(c: Context, testo: String): List<Indirizzo> = withContext(Dispatchers.IO) {
        val t = testo.trim()
        if (t.length < 3) return@withContext emptyList()
        val daGoogle = runCatching {
            @Suppress("DEPRECATION")
            Geocoder(c, Locale.getDefault()).getFromLocationName(t, 5).orEmpty().mapNotNull { a ->
                val linea = a.getAddressLine(0) ?: return@mapNotNull null
                val (nome, dove) = linea.split(",", limit = 2).let { it[0].trim() to it.getOrElse(1) { "" }.trim() }
                Indirizzo(nome, dove, Punto(a.latitude, a.longitude))
            }
        }.getOrDefault(emptyList())
        if (daGoogle.isNotEmpty()) return@withContext daGoogle
        runCatching {
            val q = URLEncoder.encode(t, "UTF-8")
            val f = JSONObject(scarica("https://photon.komoot.io/api/?limit=5&q=$q")).getJSONArray("features")
            (0 until f.length()).map { i ->
                val o = f.getJSONObject(i)
                val p = o.getJSONObject("properties")
                val xy = o.getJSONObject("geometry").getJSONArray("coordinates")
                val via = listOf(p.optString("street"), p.optString("housenumber")).filter { it.isNotBlank() }.joinToString(" ")
                val nome = p.optString("name").ifBlank { via }
                val dove = listOf(if (nome == via) "" else via, p.optString("postcode"), p.optString("city"), p.optString("country"))
                    .filter { it.isNotBlank() }.joinToString(", ")
                Indirizzo(nome, dove, Punto(xy.getDouble(1), xy.getDouble(0)))
            }.filter { it.nome.isNotBlank() }
        }.getOrDefault(emptyList())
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
