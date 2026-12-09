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
