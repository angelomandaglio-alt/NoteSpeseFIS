package it.fis.notespese

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.net.HttpURLConnection
import java.net.URL

/**
 * Cambi ufficiali (BCE, banche centrali di Bielorussia e Russia): quali
 * indirizzi chiedere e come leggere le risposte lo decide la parte comune,
 * uguale al PC; qui si fa solo lo scaricamento (il PC usa curl).
 */
object Cambi {
    private fun scarica(indirizzo: String): String {
        val c = URL(indirizzo).openConnection() as HttpURLConnection
        c.setRequestProperty("User-Agent", "NoteSpeseFIS")
        c.connectTimeout = 8_000
        c.readTimeout = 15_000
        return c.inputStream.bufferedReader().use { it.readText() }
    }

    /** Scarica un indirizzo e passa la risposta alla parte comune, che la salva. */
    suspend fun ricevi(url: String): Boolean = withContext(Dispatchers.IO) {
        runCatching { Nucleo.esegui("cambi_ricevuti", "url" to url, "testo" to scarica(url)).getOrThrow() }.isSuccess
    }

    /** Cambi di oggi, una volta al giorno (come il PC all'avvio). */
    suspend fun aggiornaOggi() {
        val url = Nucleo.esegui("cambi_da_aggiornare").getOrDefault("").lines().filter { it.isNotBlank() }
        for (u in url) ricevi(u)
    }
}
