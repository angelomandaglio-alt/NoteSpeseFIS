package it.fis.notespese

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import java.net.Inet4Address
import java.net.InetAddress
import java.net.NetworkInterface

/**
 * Rete locale per parlare con il server. Le strade possibili:
 *  - Wi-Fi (anche senza internet: Android manderebbe le app sui dati mobili,
 *    quindi per un server sulla rete del Wi-Fi si usa il Wi-Fi);
 *  - hotspot del telefono e cavo (Tethering USB): reti del telefono stesso,
 *    che si raggiungono senza forzare niente.
 * Il Wi-Fi si forza solo se il server è sulla sua rete; la ricerca prova
 * prima tutte le reti, poi il Wi-Fi.
 */
object ReteLocale {
    private var app: Context? = null
    private val COMANDI = setOf("sincronizza", "invia_nota", "cerca_server", "attiva", "versione_app", "wireguard_registra")
    /** Comandi che fuori sede passano nel collegamento sicuro. */
    private val NEL_TUNNEL = setOf("sincronizza", "invia_nota", "versione_app")

    fun inizia(c: Context) { app = c.applicationContext }

    private fun cm() = app?.getSystemService(ConnectivityManager::class.java)

    private fun wifi(cm: ConnectivityManager): Network? =
        @Suppress("DEPRECATION")
        cm.allNetworks.firstOrNull { cm.getNetworkCapabilities(it)?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true }

    private fun numero(ip: Inet4Address) = ip.address.fold(0L) { acc, b -> (acc shl 8) or (b.toLong() and 0xFF) }
    private fun maschera(p: Int) = if (p <= 0) 0L else (0xFFFFFFFFL shl (32 - p)) and 0xFFFFFFFFL
    private fun testo(v: Long) = "${(v shr 24) and 0xFF}.${(v shr 16) and 0xFF}.${(v shr 8) and 0xFF}.${v and 0xFF}"

    /** Broadcast del Wi-Fi (es. 192.168.1.255). */
    private fun broadcastWifi(cm: ConnectivityManager, n: Network?): List<String> {
        val lp = n?.let { cm.getLinkProperties(it) } ?: return emptyList()
        return lp.linkAddresses.mapNotNull { la ->
            val ip = la.address as? Inet4Address ?: return@mapNotNull null
            val m = maschera(la.prefixLength)
            testo((numero(ip) and m) or (m.inv() and 0xFFFFFFFFL))
        }
    }

    /** Broadcast di tutte le reti del telefono (Wi-Fi, hotspot, cavo). */
    private fun broadcastTutte(): List<String> = runCatching {
        NetworkInterface.getNetworkInterfaces().toList().filter { it.isUp && !it.isLoopback }
            .flatMap { i -> i.interfaceAddresses.mapNotNull { a -> (a.address as? Inet4Address)?.let { a.broadcast?.hostAddress } } }
    }.getOrDefault(emptyList())

    /** Il server (indirizzo salvato) è sulla rete del Wi-Fi? */
    private fun serverSulWifi(cm: ConnectivityManager, n: Network): Boolean {
        val url = Nucleo.campi(Nucleo.eseguiDiretto("stato").getOrDefault(""))["server"].orEmpty()
        val host = url.substringAfter("://").substringBefore('/').substringBefore(':')
        val ip = runCatching { InetAddress.getByName(host) as? Inet4Address }.getOrNull() ?: return false
        if (ip.isLoopbackAddress) return false
        val lp = cm.getLinkProperties(n) ?: return false
        return lp.linkAddresses.any { la ->
            val mio = la.address as? Inet4Address ?: return@any false
            val m = maschera(la.prefixLength)
            (numero(mio) and m) == (numero(ip) and m)
        }
    }

    private fun <T> legato(cm: ConnectivityManager, n: Network, f: () -> T): T {
        val prima = cm.boundNetworkForProcess
        cm.bindProcessToNetwork(n)
        try { return f() } finally { cm.bindProcessToNetwork(prima) }
    }

    /** Esegue `f` sul Wi-Fi se il server è lì, altrimenti senza forzare. */
    fun <T> suWifi(f: () -> T): T {
        val cm = cm() ?: return f()
        val w = wifi(cm) ?: return f()
        return if (serverSulWifi(cm, w)) legato(cm, w, f) else f()
    }

    /** Comandi di rete: sulla rete giusta e con i broadcast per la ricerca. */
    fun esegui(comando: String, argomenti: Array<out Pair<String, String>>, f: (Array<out Pair<String, String>>) -> Result<String>): Result<String> {
        val cm = cm()
        if (comando !in COMANDI || cm == null) return f(argomenti)
        val w = wifi(cm)
        val tutte = (broadcastTutte() + broadcastWifi(cm, w)).distinct().joinToString(",")
        val conTutte = arrayOf(*argomenti, "broadcast" to tutte)
        if (comando == "cerca_server") {
            // prima su tutte le reti (cavo, hotspot, Wi-Fi con internet), poi forzando il Wi-Fi
            val r = f(conTutte)
            if (r.isSuccess || w == null) return r
            return legato(cm, w) { f(arrayOf(*argomenti, "broadcast" to broadcastWifi(cm, w).joinToString(","))) }
        }
        val r = if (w == null || !serverSulWifi(cm, w)) f(conTutte) else legato(cm, w) { f(conTutte) }
        return if (comando in NEL_TUNNEL) fuoriSede(r) { f(conTutte) } else r
    }

    /**
     * Server non raggiungibile e collegamento sicuro pronto: si riprova nel
     * tunnel WireGuard (acceso solo per questo, poi spento).
     */
    private fun fuoriSede(r: Result<String>, f: () -> Result<String>): Result<String> {
        val m = r.exceptionOrNull()?.message.orEmpty()
        if (r.isSuccess || !m.contains("non raggiungibile") || !Tunnel.pronto()) return r
        val c = app ?: return r
        if (!Tunnel.permesso(c)) return Result.failure(Exception("fuori sede: consenti il collegamento sicuro (Impostazioni › Collegamento sicuro › Consenti), poi riprova"))
        return runCatching { Tunnel.dentro { f() } }.fold({ it }, { Result.failure<String>(it) }).let { x ->
            val e = x.exceptionOrNull()?.message.orEmpty()
            if (x.isSuccess) x
            else if (Tunnel.dati()?.get("aggiunto") != "1") Result.failure(Exception("collegamento sicuro senza risposta: l'ufficio deve ancora aggiungere questo telefono al WireGuard (impronta ${Tunnel.impronta()}). $e"))
            else Result.failure(Exception("collegamento sicuro: $e"))
        }
    }
}
