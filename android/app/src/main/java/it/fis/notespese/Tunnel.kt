package it.fis.notespese

import android.content.Context
import android.net.VpnService
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.wireguard.android.backend.GoBackend
import com.wireguard.config.Config
import com.wireguard.crypto.KeyPair
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * **Collegamento sicuro fuori sede** (WireGuard dentro l'app, nessuna app da
 * installare).
 *
 *  - La coppia di chiavi nasce qui: la privata resta sul telefono, cifrata
 *    con una chiave della cassaforte di Android (Keystore); al server Note
 *    Spese va solo la pubblica.
 *  - In ufficio, dopo l'attivazione e a ogni sincronizzazione riuscita, il
 *    telefono manda la chiave pubblica e riceve i dati del WireGuard
 *    dell'azienda (endpoint, chiave pubblica, reti, il suo indirizzo).
 *  - Fuori sede, se il server non si raggiunge, il tunnel si accende solo per
 *    la sincronizzazione (o l'invio della nota) e poi si spegne.
 */
object Tunnel {
    private const val ALIAS = "notespese_wireguard"
    private const val PREF = "collegamento_sicuro"
    private var app: Context? = null
    private var backend: GoBackend? = null
    private val galleria = object : com.wireguard.android.backend.Tunnel {
        override fun getName() = "notespese"
        override fun onStateChange(newState: com.wireguard.android.backend.Tunnel.State) {}
    }

    /** Per la pagina Impostazioni: acceso mentre sincronizza nel tunnel. */
    var acceso by mutableStateOf(false)
    /** Cresce quando cambiano i dati (Impostazioni li rilegge). */
    var versione by mutableStateOf(0)

    fun inizia(c: Context) { app = c.applicationContext }

    private fun prefs() = app!!.getSharedPreferences(PREF, Context.MODE_PRIVATE)

    // ---- chiavi ----

    /** Chiave AES nella cassaforte di Android: non esce dal telefono. */
    private fun cassaforte(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val g = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        g.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return g.generateKey()
    }

    private fun b64(b: ByteArray) = Base64.encodeToString(b, Base64.NO_WRAP)
    private fun da64(t: String) = Base64.decode(t, Base64.NO_WRAP)

    private fun cifra(t: String): String {
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.ENCRYPT_MODE, cassaforte())
        return b64(c.iv) + ":" + b64(c.doFinal(t.toByteArray()))
    }

    private fun decifra(t: String): String? = runCatching {
        val (iv, x) = t.split(':')
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.DECRYPT_MODE, cassaforte(), GCMParameterSpec(128, da64(iv)))
        String(c.doFinal(da64(x)))
    }.getOrNull()

    private fun privata(): String? = prefs().getString("privata", null)?.let { decifra(it) }

    /** Chiave pubblica del telefono; la coppia nasce la prima volta. */
    @Synchronized
    fun chiavePubblica(): String {
        val p = prefs().getString("pubblica", null)
        if (p != null && privata() != null) return p
        val kp = KeyPair()
        prefs().edit()
            .putString("privata", cifra(kp.privateKey.toBase64()))
            .putString("pubblica", kp.publicKey.toBase64())
            .apply()
        return kp.publicKey.toBase64()
    }

    /** Impronta da confrontare con quella della pagina Utenti del server. */
    fun impronta(): String = Nucleo.eseguiDiretto("impronta_chiave", "chiave" to chiavePubblica()).getOrDefault("")

    // ---- dati dal server ----

    /** Dati del WireGuard dell'azienda ricevuti dal server (null: non configurato). */
    fun dati(): Map<String, String>? = prefs().getString("config", null)?.let { Nucleo.campi(it) }

    fun pronto(): Boolean = prefs().getString("config", null) != null && privata() != null

    /** Permesso VPN di Android già dato (si chiede una volta). */
    fun permesso(c: Context): Boolean = VpnService.prepare(c) == null

    /**
     * Manda la chiave pubblica al server e salva i dati del tunnel. Si fa in
     * ufficio (dopo l'attivazione e a ogni sincronizzazione riuscita): con il
     * server raggiungibile, mai dentro il tunnel.
     */
    fun registra() {
        val r = Nucleo.esegui("wireguard_registra", "pubblica" to chiavePubblica())
        r.onSuccess { t ->
            if (t.trim() == "nessuno") prefs().edit().remove("config").apply()
            else prefs().edit().putString("config", t.trim()).apply()
            versione++
        }
    }

    /** Indirizzo e porta del server salvato in Note Spese. */
    private fun server(): Pair<String, Int>? {
        val url = Nucleo.campi(Nucleo.eseguiDiretto("stato").getOrDefault(""))["server"].orEmpty()
        val hp = url.substringAfter("://").substringBefore('/')
        val host = hp.substringBefore(':').ifEmpty { return null }
        return host to (hp.substringAfter(':', "80").toIntOrNull() ?: 80)
    }

    /** La VPN è in uso per quest'app (Android l'ha attivata)? */
    private fun vpnAttiva(c: Context): Boolean {
        val cm = c.getSystemService(android.net.ConnectivityManager::class.java) ?: return false
        @Suppress("DEPRECATION")
        return cm.allNetworks.any { cm.getNetworkCapabilities(it)?.hasTransport(android.net.NetworkCapabilities.TRANSPORT_VPN) == true }
    }

    /**
     * Fino a 8 secondi: aspetta che la VPN sia attiva e che il server accetti il
     * collegamento nel tunnel. Ritorna i millisecondi che ci sono voluti, o
     * un errore che dice dove si è fermato.
     */
    private fun aspettaServer(c: Context): Long {
        val inizio = System.currentTimeMillis()
        val (host, porta) = server() ?: error("indirizzo del server mancante")
        var vpn = false
        var ultimo = ""
        while (System.currentTimeMillis() - inizio < 8000) {
            vpn = vpn || vpnAttiva(c)
            if (vpn) {
                val ok = runCatching { java.net.Socket().use { it.connect(java.net.InetSocketAddress(host, porta), 1500) } }
                if (ok.isSuccess) return System.currentTimeMillis() - inizio
                ultimo = ok.exceptionOrNull()?.message.orEmpty()
            }
            Thread.sleep(300)
        }
        error(if (!vpn) "Android non ha attivato la VPN (permesso VPN, o un'altra VPN sempre attiva?)" else "tunnel acceso ma $host:$porta non risponde ($ultimo): sul WireGuard controlla inoltro, masquerade e firewall verso il server")
    }

    /** Prova da Impostazioni: accende il tunnel, raggiunge il server, lo spegne. */
    fun prova(): String = runCatching {
        val inizio = System.currentTimeMillis()
        // «dentro» accende il tunnel e aspetta che il server risponda
        dentro { }
        "Collegamento sicuro riuscito: server raggiunto nel tunnel in ${System.currentTimeMillis() - inizio} ms."
    }.getOrElse { "Collegamento sicuro non riuscito: ${it.message}" }

    /** Esegue `f` dentro il tunnel: lo accende, aspetta `f`, lo spegne. */
    @Synchronized
    fun <T> dentro(f: () -> T): T {
        val c = app ?: error("app non pronta")
        val cfg = prefs().getString("config", null) ?: error("collegamento sicuro non configurato dall'ufficio")
        val chiave = privata() ?: error("chiave del telefono non leggibile: riattiva il telefono")
        // il tunnel vale solo per quest'app: gli altri programmi del telefono non ci passano
        val testo = Nucleo.eseguiDiretto("wireguard_config", "config" to cfg, "privata" to chiave).getOrThrow()
            .replaceFirst("[Interface]\n", "[Interface]\nIncludedApplications = ${c.packageName}\n")
        val config = Config.parse(testo.byteInputStream())
        val b = backend ?: GoBackend(c).also { backend = it }
        acceso = true
        try {
            b.setState(galleria, com.wireguard.android.backend.Tunnel.State.UP, config)
            // Android mette in uso la VPN dopo qualche istante: prima di partire si
            // aspetta che il server risponda nel tunnel (altrimenti il primo
            // collegamento esce ancora dai dati mobili e resta fermo lì)
            aspettaServer(c)
            return f()
        } finally {
            runCatching { b.setState(galleria, com.wireguard.android.backend.Tunnel.State.DOWN, null) }
            acceso = false
        }
    }
}
