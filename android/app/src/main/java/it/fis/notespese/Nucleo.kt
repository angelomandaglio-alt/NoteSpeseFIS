package it.fis.notespese

import java.net.URLDecoder
import java.net.URLEncoder

/**
 * Ponte con la libreria comune in Rust (la stessa del PC): una sola funzione,
 * comandi di testo. La risposta ha sulla prima riga «ok» o «errore».
 */
object Nucleo {
    init {
        System.loadLibrary("notespese")
    }

    @JvmStatic
    private external fun chiama(comando: String, argomenti: String): String

    private var aperto = false

    /** Apre l'archivio (dall'app o dal servizio che legge le notifiche), una volta. */
    @Synchronized
    fun apri(c: android.content.Context) {
        if (aperto) return
        ReteLocale.inizia(c)
        Tunnel.inizia(c)
        // ANDROID_ID: fisso per questo telefono (anche dopo cancellazione dei dati):
        // riattivandolo resta un dispositivo solo sul server. Il MAC Android non lo dà più.
        @android.annotation.SuppressLint("HardwareIds")
        val apparecchio = android.provider.Settings.Secure.getString(c.contentResolver, android.provider.Settings.Secure.ANDROID_ID).orEmpty()
        aperto = esegui("apri", "cartella" to c.filesDir.resolve("dati").absolutePath, "apparecchio" to apparecchio).isSuccess
    }

    /** Esegue un comando: il contenuto della risposta, o un errore. */
    fun esegui(comando: String, vararg argomenti: Pair<String, String>): Result<String> =
        ReteLocale.esegui(comando, argomenti) { esegui0(comando, it) }

    /** Senza passare dalla rete locale (per chiedere lo stato da ReteLocale). */
    fun eseguiDiretto(comando: String, vararg argomenti: Pair<String, String>): Result<String> = esegui0(comando, argomenti)

    private fun esegui0(comando: String, argomenti: Array<out Pair<String, String>>): Result<String> {
        val corpo = argomenti.joinToString("&") { (k, v) -> "${codifica(k)}=${codifica(v)}" }
        val r = chiama(comando, corpo)
        val testo = r.substringAfter('\n', "")
        return if (r.startsWith("ok")) Result.success(testo) else Result.failure(Exception(testo))
    }

    /** Campi di una risposta `chiave=valore&…`. */
    fun campi(t: String): Map<String, String> =
        t.trim().split('&').filter { it.isNotEmpty() }.associate {
            val k = it.substringBefore('=')
            val v = it.substringAfter('=', "")
            decodifica(k) to decodifica(v)
        }

    private fun codifica(t: String) = URLEncoder.encode(t, "UTF-8").replace("+", "%20")
    private fun decodifica(t: String) = URLDecoder.decode(t, "UTF-8")
}
