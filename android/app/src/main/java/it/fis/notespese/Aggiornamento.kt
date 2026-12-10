package it.fis.notespese

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

/**
 * Versione nuova dell'app pronta sul server: si scarica dal server sulla
 * rete locale e si installa (Android chiede conferma).
 */
object Aggiornamento {
    /** (nome della versione, indirizzo da cui scaricarla), se ce n'è una più nuova. */
    var disponibile by mutableStateOf<Pair<String, String>?>(null)

    private fun versioneInstallata(c: Context): Long =
        androidx.core.content.pm.PackageInfoCompat.getLongVersionCode(c.packageManager.getPackageInfo(c.packageName, 0))

    /** Chiede al server (dopo la sincronizzazione): non dà errori, al massimo niente. */
    fun controlla(c: Context) {
        val v = Nucleo.esegui("versione_app").map { Nucleo.campi(it) }.getOrNull() ?: return
        val codice = v["codice"]?.toLongOrNull() ?: 0
        disponibile = if (codice > versioneInstallata(c) && !v["scarica"].isNullOrEmpty()) v["nome"].orEmpty() to v["scarica"].orEmpty() else null
    }

    /** Scarica l'APK nella cache (sul Wi-Fi), con l'avanzamento da 0 a 1. */
    fun scarica(c: Context, indirizzo: String, avanzamento: (Float) -> Unit): File = ReteLocale.suWifi {
        val cartella = File(c.cacheDir, "aggiornamento").apply { mkdirs() }
        val f = File(cartella, "NoteSpeseFIS.apk")
        val con = URL(indirizzo).openConnection() as HttpURLConnection
        con.connectTimeout = 10_000
        con.readTimeout = 60_000
        try {
            if (con.responseCode != 200) error(con.errorStream?.bufferedReader()?.readText()?.ifBlank { null } ?: "il server ha risposto ${con.responseCode}")
            val totale = con.contentLengthLong
            var letti = 0L
            con.inputStream.use { i ->
                f.outputStream().use { o ->
                    val b = ByteArray(64 * 1024)
                    while (true) {
                        val n = i.read(b)
                        if (n < 0) break
                        o.write(b, 0, n)
                        letti += n
                        if (totale > 0) avanzamento(letti.toFloat() / totale)
                    }
                }
            }
            f
        } finally { con.disconnect() }
    }

    /** Apre l'installazione di Android. */
    fun installa(c: Context, f: File) {
        val uri = FileProvider.getUriForFile(c, "${c.packageName}.foto", f)
        c.startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK))
    }
}

/** Riquadro in cima alle trasferte quando c'è una versione nuova. */
@Composable
fun AvvisoAggiornamento() {
    val (nome, indirizzo) = Aggiornamento.disponibile ?: return
    val c = LocalContext.current
    val scope = rememberCoroutineScope()
    var avanzamento by remember { mutableStateOf<Float?>(null) }
    var errore by remember { mutableStateOf("") }
    Card(shape = RoundedCornerShape(16.dp), colors = CardDefaults.cardColors(containerColor = Color(0xFFE7F1FB)), modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("È pronta la versione $nome dell'app", fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Color(0xFF1B3F66))
            Text("Si scarica dal server dell'ufficio (o dal PC) sulla rete locale. Se il telefono blocca l'installazione, spegni per un momento il Blocco automatico (Impostazioni › Sicurezza) e poi riaccendilo.", fontSize = 14.sp, color = Tema.testo)
            avanzamento?.let { LinearProgressIndicator(progress = { it }, modifier = Modifier.fillMaxWidth()) }
            if (errore.isNotEmpty()) Text(errore, fontSize = 14.sp, color = Tema.avviso)
            Button(
                onClick = {
                    errore = ""; avanzamento = 0f
                    scope.launch {
                        val r = withContext(Dispatchers.IO) { runCatching { Aggiornamento.scarica(c, indirizzo) { p -> avanzamento = p } } }
                        avanzamento = null
                        r.onSuccess { Aggiornamento.installa(c, it) }.onFailure { errore = "Non scaricata: ${it.message}" }
                    }
                },
                enabled = avanzamento == null, modifier = Modifier.fillMaxWidth().height(50.dp), shape = RoundedCornerShape(12.dp),
            ) { Text(if (avanzamento == null) "Aggiorna l'app" else "Scarico…", fontSize = 16.sp) }
        }
    }
}
