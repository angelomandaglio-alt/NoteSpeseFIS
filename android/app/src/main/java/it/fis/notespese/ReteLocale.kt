package it.fis.notespese

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import java.net.Inet4Address

/**
 * Rete locale per parlare con il server: quando il Wi-Fi non ha internet
 * (hotspot, rete del cliente), Android tende a mandare le app sui dati
 * mobili e il server non si raggiunge. Durante sincronizzazione, invio e
 * ricerca si usa il Wi-Fi; poi si torna come prima.
 */
object ReteLocale {
    private var app: Context? = null
    private val COMANDI = setOf("sincronizza", "invia_nota", "cerca_server", "attiva", "versione_app")

    fun inizia(c: Context) { app = c.applicationContext }

    private fun cm() = app?.getSystemService(ConnectivityManager::class.java)

    private fun wifi(cm: ConnectivityManager): Network? =
        @Suppress("DEPRECATION")
        cm.allNetworks.firstOrNull { cm.getNetworkCapabilities(it)?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true }

    /** Indirizzi di broadcast del Wi-Fi (es. 192.168.1.255), per cercare il server. */
    private fun broadcast(cm: ConnectivityManager, n: Network?): String {
        val lp = n?.let { cm.getLinkProperties(it) } ?: return ""
        return lp.linkAddresses.mapNotNull { la ->
            val ip = la.address as? Inet4Address ?: return@mapNotNull null
            val p = la.prefixLength
            val v = ip.address.fold(0L) { acc, b -> (acc shl 8) or (b.toLong() and 0xFF) }
            val maschera = if (p == 0) 0L else (0xFFFFFFFFL shl (32 - p)) and 0xFFFFFFFFL
            val b = (v and maschera) or (maschera.inv() and 0xFFFFFFFFL)
            "${(b shr 24) and 0xFF}.${(b shr 16) and 0xFF}.${(b shr 8) and 0xFF}.${b and 0xFF}"
        }.joinToString(",")
    }

    /** Esegue `f` sul Wi-Fi (se c'è), poi torna come prima. */
    fun <T> suWifi(f: () -> T): T {
        val cm = cm() ?: return f()
        val w = wifi(cm) ?: return f()
        val prima = cm.boundNetworkForProcess
        cm.bindProcessToNetwork(w)
        try { return f() } finally { cm.bindProcessToNetwork(prima) }
    }

    /** Comandi di rete: sul Wi-Fi (se c'è) e con i broadcast per la ricerca. */
    fun esegui(comando: String, argomenti: Array<out Pair<String, String>>, f: (Array<out Pair<String, String>>) -> Result<String>): Result<String> {
        val cm = cm()
        if (comando !in COMANDI || cm == null) return f(argomenti)
        val w = wifi(cm)
        val tutti = arrayOf(*argomenti, "broadcast" to broadcast(cm, w))
        if (w == null) return f(tutti)
        val prima = cm.boundNetworkForProcess
        cm.bindProcessToNetwork(w)
        try { return f(tutti) } finally { cm.bindProcessToNetwork(prima) }
    }
}
