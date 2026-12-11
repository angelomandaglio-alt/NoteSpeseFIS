package it.fis.notespese

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color as AColor
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.rememberTransformableState
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

/** Il PDF della nota spese, fatto dalla libreria comune (uguale a quello del PC). */
object PdfNota {
    suspend fun crea(c: Context, trasferta: String): Result<File> = withContext(Dispatchers.IO) {
        val dir = File(c.cacheDir, "pdf").apply { mkdirs() }
        Nucleo.esegui("pdf_nota", "trasferta" to trasferta, "cartella" to dir.absolutePath).map { File(Nucleo.campi(it)["file"].orEmpty()) }
    }

    /** Mail con il PDF allegato e i destinatari già scritti (solo app di posta). */
    fun email(c: Context, pdf: File, a: List<String>, testo: String) {
        val uri = FileProvider.getUriForFile(c, "${c.packageName}.foto", pdf)
        val i = Intent(Intent.ACTION_SEND).apply {
            type = "application/pdf"
            putExtra(Intent.EXTRA_EMAIL, a.toTypedArray())
            putExtra(Intent.EXTRA_SUBJECT, "Nota spese " + pdf.nameWithoutExtension)
            putExtra(Intent.EXTRA_TEXT, testo.ifBlank { "In allegato la nota spese." })
            putExtra(Intent.EXTRA_STREAM, uri)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            selector = Intent(Intent.ACTION_SENDTO, android.net.Uri.parse("mailto:"))
        }
        c.startActivity(Intent.createChooser(i, "Manda la mail con…"))
    }

    /** WhatsApp aperto sulla chat del contatto con il PDF allegato (l'invio lo confermi in WhatsApp). */
    fun whatsapp(c: Context, pdf: File, numero: String, testo: String) {
        val uri = FileProvider.getUriForFile(c, "${c.packageName}.foto", pdf)
        val cifre = numero.filter { it.isDigit() }
        fun intento(pacchetto: String) = Intent(Intent.ACTION_SEND).apply {
            type = "application/pdf"
            setPackage(pacchetto)
            putExtra(Intent.EXTRA_STREAM, uri)
            if (testo.isNotBlank()) putExtra(Intent.EXTRA_TEXT, testo)
            putExtra("jid", "$cifre@s.whatsapp.net")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        for (p in listOf("com.whatsapp", "com.whatsapp.w4b")) {
            try { c.startActivity(intento(p)); return } catch (e: android.content.ActivityNotFoundException) { }
        }
        condividi(c, pdf, testo)
    }

    /** Apre la scelta dell'app (email, WhatsApp…) con il PDF allegato. */
    fun condividi(c: Context, pdf: File, testo: String) {
        val uri = FileProvider.getUriForFile(c, "${c.packageName}.foto", pdf)
        val i = Intent(Intent.ACTION_SEND).apply {
            type = "application/pdf"
            putExtra(Intent.EXTRA_STREAM, uri)
            putExtra(Intent.EXTRA_SUBJECT, pdf.nameWithoutExtension)
            if (testo.isNotBlank()) putExtra(Intent.EXTRA_TEXT, testo)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        c.startActivity(Intent.createChooser(i, "Manda la nota spese con…"))
    }

    /** Le pagine del PDF come immagini (larghezza in pixel). */
    suspend fun pagine(pdf: File, larghezza: Int): List<Bitmap> = withContext(Dispatchers.IO) {
        ParcelFileDescriptor.open(pdf, ParcelFileDescriptor.MODE_READ_ONLY).use { fd ->
            PdfRenderer(fd).use { r ->
                (0 until r.pageCount).map { n ->
                    r.openPage(n).use { p ->
                        val h = (larghezza.toFloat() * p.height / p.width).toInt()
                        Bitmap.createBitmap(larghezza, h, Bitmap.Config.ARGB_8888).also { b ->
                            b.eraseColor(AColor.WHITE)
                            p.render(b, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                        }
                    }
                }
            }
        }
    }
}

private fun leggiNota(trasferta: String): Pair<Map<String, String>, List<Map<String, String>>> {
    val righe = Nucleo.esegui("nota", "trasferta" to trasferta).getOrDefault("").lines().filter { it.isNotBlank() }.map { Nucleo.campi(it) }
    return (righe.firstOrNull() ?: emptyMap()) to righe.drop(1)
}

@Composable
private fun Riga(sinistra: String, destra: String, forte: Boolean = false, colore: Color = Tema.testo) {
    Row(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        Text(sinistra, fontSize = 16.sp, modifier = Modifier.weight(1f), fontWeight = if (forte) FontWeight.Bold else FontWeight.Normal)
        Text(destra, fontSize = 16.sp, fontWeight = if (forte) FontWeight.Bold else FontWeight.Medium, color = colore)
    }
}

// ----------------------------------------------------------------------
// Nota spese: riepilogo, anteprima, invio
// ----------------------------------------------------------------------

@Composable
fun SchermataNota(trasferta: String, titolo: String, vai: (Schermo) -> Unit, indietro: () -> Unit) {
    val contesto = LocalContext.current
    val scope = rememberCoroutineScope()
    var n by remember { mutableStateOf(emptyMap<String, String>()) }
    var cat by remember { mutableStateOf(emptyList<Map<String, String>>()) }
    var occupato by remember { mutableStateOf("") }
    var errore by remember { mutableStateOf("") }
    LaunchedEffect(trasferta) { val (a, b) = leggiNota(trasferta); n = a; cat = b }

    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding()) {
        BarraIndietro("Nota spese", titolo, indietro)
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            val stato = n["stato"].orEmpty()
            if (stato.isNotEmpty()) {
                val colore = when (stato) { "Respinta" -> Tema.avviso; "Approvata", "Da rimborsare", "Rimborsata" -> Color(0xFF1E5E2E); else -> Tema.blu }
                Card(shape = RoundedCornerShape(14.dp), colors = CardDefaults.cardColors(containerColor = Color.White), modifier = Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(14.dp)) {
                        Text("Sul server: $stato", fontSize = 17.sp, fontWeight = FontWeight.Bold, color = colore)
                        if (n["motivo"].orEmpty().isNotEmpty()) Text("«${n["motivo"]}»", fontSize = 15.sp, color = Tema.avviso)
                        if (stato == "Respinta") Text("Correggi e invia di nuovo.", fontSize = 14.sp, color = Tema.grigio)
                    }
                }
            }
            Card(shape = RoundedCornerShape(14.dp), colors = CardDefaults.cardColors(containerColor = Color.White), modifier = Modifier.fillMaxWidth()) {
                Column(Modifier.padding(14.dp)) {
                    Text("PER CATEGORIA", fontSize = 13.sp, color = Tema.grigio, fontWeight = FontWeight.Bold)
                    cat.forEach { Riga(it["categoria"].orEmpty(), it["euro"].orEmpty()) }
                    HorizontalDivider(Modifier.padding(vertical = 4.dp))
                    Riga("Totale", n["totale"].orEmpty(), forte = true)
                }
            }
            Card(shape = RoundedCornerShape(14.dp), colors = CardDefaults.cardColors(containerColor = Color.White), modifier = Modifier.fillMaxWidth()) {
                Column(Modifier.padding(14.dp)) {
                    Text("PAGAMENTO", fontSize = 13.sp, color = Tema.grigio, fontWeight = FontWeight.Bold)
                    Riga("Carta aziendale", n["carta"].orEmpty())
                    Riga("Anticipate da me (da rimborsare)", n["mie"].orEmpty(), forte = true, colore = Tema.blu)
                }
            }
            val senza = n["senza_foto"]?.toIntOrNull() ?: 0
            if (senza > 0) Text(if (senza == 1) "1 spesa senza foto dello scontrino" else "$senza spese senza foto dello scontrino", fontSize = 15.sp, color = ARANCIO)
            if (n["inviabile"] == "0" && n["perche"].orEmpty().isNotEmpty() && stato.isEmpty()) Text(n["perche"].orEmpty(), fontSize = 15.sp, color = Tema.grigio)
            if (occupato.isNotEmpty()) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                CircularProgressIndicator(Modifier.size(22.dp)); Text(occupato, fontSize = 15.sp)
            }
            if (errore.isNotEmpty()) Text(errore, fontSize = 15.sp, color = Tema.avviso)
        }
        Row(Modifier.fillMaxWidth().background(Color.White).padding(16.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            OutlinedButton(
                onClick = {
                    occupato = "Preparo il PDF…"; errore = ""
                    scope.launch {
                        PdfNota.crea(contesto, trasferta).onSuccess { vai(Schermo.Anteprima(trasferta, titolo, it.absolutePath)) }.onFailure { errore = it.message ?: "PDF non creato" }
                        occupato = ""
                    }
                },
                enabled = occupato.isEmpty() && (n["spese"]?.toIntOrNull() ?: 0) + cat.size > 0,
                modifier = Modifier.weight(1f).height(56.dp), shape = RoundedCornerShape(14.dp),
            ) { Text("Anteprima", fontSize = 16.sp) }
            Button(
                onClick = { vai(Schermo.Invio(trasferta, titolo)) },
                enabled = occupato.isEmpty() && cat.isNotEmpty(),
                modifier = Modifier.weight(1f).height(56.dp), shape = RoundedCornerShape(14.dp),
            ) { Text("Invia…", fontSize = 16.sp) }
        }
    }
}

/** Anteprima del PDF: le pagine una alla volta, due dita per ingrandire. */
@Composable
fun SchermataAnteprima(trasferta: String, titolo: String, file: String, vai: (Schermo) -> Unit, indietro: () -> Unit) {
    val contesto = LocalContext.current
    var pagine by remember { mutableStateOf(emptyList<Bitmap>()) }
    var i by remember { mutableIntStateOf(0) }
    var scala by remember { mutableFloatStateOf(1f) }
    var spostamento by remember { mutableStateOf(androidx.compose.ui.geometry.Offset.Zero) }
    val stato = rememberTransformableState { z, p, _ -> scala = (scala * z).coerceIn(1f, 5f); spostamento += p }
    LaunchedEffect(file) {
        pagine = runCatching { PdfNota.pagine(File(file), contesto.resources.displayMetrics.widthPixels * 2) }.getOrDefault(emptyList())
    }
    fun pagina(n: Int) { if (pagine.isNotEmpty()) { i = (n + pagine.size) % pagine.size; scala = 1f; spostamento = androidx.compose.ui.geometry.Offset.Zero } }

    Column(Modifier.fillMaxSize().background(Color(0xFF5B6470)).systemBarsPadding()) {
        BarraIndietro("Anteprima PDF", titolo, indietro)
        Box(Modifier.weight(1f).fillMaxWidth().transformable(stato).padding(10.dp), contentAlignment = Alignment.Center) {
            val b = pagine.getOrNull(i)
            if (b == null) CircularProgressIndicator(color = Color.White)
            else Image(b.asImageBitmap(), "Pagina ${i + 1} della nota spese", modifier = Modifier.fillMaxSize()
                .graphicsLayer(scaleX = scala, scaleY = scala, translationX = spostamento.x, translationY = spostamento.y))
        }
        Row(Modifier.fillMaxWidth().background(Color(0xFF3D444D)).padding(horizontal = 8.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = { pagina(i - 1) }, enabled = pagine.size > 1) { Text("Prima", color = Color.White, fontSize = 16.sp) }
            Text(if (pagine.isEmpty()) "" else "Pagina ${i + 1} di ${pagine.size}", color = Color.White, fontSize = 15.sp, modifier = Modifier.weight(1f), textAlign = androidx.compose.ui.text.style.TextAlign.Center)
            TextButton(onClick = { pagina(i + 1) }, enabled = pagine.size > 1) { Text("Dopo", color = Color.White, fontSize = 16.sp) }
        }
        Row(Modifier.fillMaxWidth().background(Color.White).padding(16.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            OutlinedButton(onClick = { PdfNota.condividi(contesto, File(file), "") }, modifier = Modifier.weight(1f).height(56.dp), shape = RoundedCornerShape(14.dp)) {
                Text("Condividi", fontSize = 16.sp)
            }
            Button(onClick = { vai(Schermo.Invio(trasferta, titolo)) }, modifier = Modifier.weight(1f).height(56.dp), shape = RoundedCornerShape(14.dp)) {
                Text("Invia…", fontSize = 16.sp)
            }
        }
    }
}

/** Come mandare la nota: all'ufficio con il programma, oppure il PDF per email o WhatsApp. */
@Composable
fun SchermataInvio(trasferta: String, titolo: String, fatto: () -> Unit, impostazioni: () -> Unit, indietro: () -> Unit) {
    val contesto = LocalContext.current
    val scope = rememberCoroutineScope()
    var n by remember { mutableStateOf(emptyMap<String, String>()) }
    var modo by remember { mutableStateOf("ufficio") }
    var messaggio by remember { mutableStateOf("") }
    var occupato by remember { mutableStateOf("") }
    var errore by remember { mutableStateOf("") }
    var conferma by remember { mutableStateOf(false) }
    var indirizzi by remember { mutableStateOf(emptyList<String>()) }
    var contatti by remember { mutableStateOf(emptyList<Pair<String, String>>()) }
    var tolti by remember { mutableStateOf(emptySet<String>()) }
    var contatto by remember { mutableIntStateOf(0) }
    LaunchedEffect(trasferta) {
        n = leggiNota(trasferta).first
        if (n["inviabile"] != "1") modo = "email"
        val (e, w) = destinatariSalvati(); indirizzi = e; contatti = w
    }
    val ufficioPossibile = n["inviabile"] == "1"

    fun inviaUfficio() {
        occupato = "Invio al server…"; errore = ""
        scope.launch {
            val r = withContext(Dispatchers.IO) { Nucleo.esegui("invia_nota", "trasferta" to trasferta) }
            occupato = ""
            r.onSuccess { fatto() }.onFailure { errore = it.message ?: "non inviata" }
        }
    }
    fun mandaPdf() {
        occupato = "Preparo il PDF…"; errore = ""
        scope.launch {
            PdfNota.crea(contesto, trasferta).onSuccess { pdf ->
                when (modo) {
                    "email" -> PdfNota.email(contesto, pdf, indirizzi.filter { it !in tolti }, messaggio)
                    else -> contatti.getOrNull(contatto)?.let { PdfNota.whatsapp(contesto, pdf, it.second, messaggio) } ?: PdfNota.condividi(contesto, pdf, messaggio)
                }
            }.onFailure { errore = it.message ?: "PDF non creato" }
            occupato = ""
        }
    }

    if (conferma) {
        AlertDialog(
            onDismissRequest = { conferma = false },
            title = { Text("Inviare la nota spese?") },
            text = { Text("Va al responsabile per l'approvazione. La trasferta diventa «inviata» e non si cambia più, salvo se viene respinta.") },
            confirmButton = { TextButton(onClick = { conferma = false; inviaUfficio() }) { Text("Sì, invia") } },
            dismissButton = { TextButton(onClick = { conferma = false }) { Text("Annulla") } },
        )
    }

    @Composable
    fun Scelta(chiave: String, titoloScelta: String, sotto: String, attiva: Boolean = true) {
        val scelto = modo == chiave
        Row(
            Modifier.fillMaxWidth().clip14().background(Color.White)
                .border(if (scelto) 2.dp else 1.dp, if (scelto) Tema.blu else Color(0xFFB9C0C8), RoundedCornerShape(14.dp))
                .clickable(enabled = attiva) { modo = chiave }.padding(horizontal = 14.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            // icona come nel prototipo: ufficio blu, email arancio, WhatsApp verde
            val (icona, fondo, colore) = when (chiave) {
                "ufficio" -> Triple(Icone.ufficio, Color(0xFFE7F1FB), Tema.blu)
                "email" -> Triple(Icone.email, Color(0xFFFFF1E0), Color(0xFFB35C00))
                else -> Triple(Icone.whatsapp, Color(0xFFE5F4E4), Color(0xFF1E7A3C))
            }
            Box(Modifier.size(48.dp).background(fondo, RoundedCornerShape(14.dp)), contentAlignment = Alignment.Center) {
                Icon(icona, null, tint = colore, modifier = Modifier.size(28.dp))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(titoloScelta, fontSize = 19.sp, fontWeight = FontWeight.Medium, color = if (attiva) Tema.testo else Tema.grigio)
                Text(sotto, fontSize = 15.sp, color = Tema.grigio)
            }
        }
    }

    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding().imePadding()) {
        BarraIndietro("Invia la nota spese", titolo, indietro)
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Card(shape = RoundedCornerShape(14.dp), colors = CardDefaults.cardColors(containerColor = Color.White), modifier = Modifier.fillMaxWidth()) {
                Column(Modifier.padding(14.dp)) {
                    Text(titolo, fontSize = 17.sp, fontWeight = FontWeight.Medium)
                    Text("${n["spese"].orEmpty()} spese · totale ${n["totale"].orEmpty()}", fontSize = 15.sp)
                    Text("Da rimborsare ${n["mie"].orEmpty()}", fontSize = 15.sp, color = Tema.blu, fontWeight = FontWeight.Bold)
                }
            }
            Text("Come la invio", fontSize = 16.sp, fontWeight = FontWeight.Medium, color = GRIGIO_SCURO)
            Scelta("ufficio", "All'ufficio, con il programma",
                if (ufficioPossibile) "Va al responsabile per l'approvazione, poi all'amministrazione." else n["perche"].orEmpty(), ufficioPossibile)
            Scelta("email", "Per email, come PDF", "Il PDF con i giustificativi, allegato a una mail. È una copia: non chiude la nota.")
            Scelta("whatsapp", "Con WhatsApp, come PDF", "Si apre la chat con il PDF allegato; premi Invia in WhatsApp.")
            if (modo == "email") {
                if (indirizzi.isEmpty()) Text("Nessun indirizzo salvato: lo scrivi nella mail, o lo aggiungi nelle impostazioni.", fontSize = 14.sp, color = Tema.grigio)
                indirizzi.forEach { a ->
                    Row(Modifier.fillMaxWidth().clickable { tolti = if (a in tolti) tolti - a else tolti + a }, verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(checked = a !in tolti, onCheckedChange = { tolti = if (it) tolti - a else tolti + a })
                        Text(a, fontSize = 16.sp)
                    }
                }
                TextButton(onClick = impostazioni) { Text("Indirizzi nelle impostazioni", fontSize = 14.sp) }
            }
            if (modo == "whatsapp") {
                if (contatti.isEmpty()) Text("Nessun contatto salvato: sceglierai la chat in WhatsApp, o lo aggiungi nelle impostazioni.", fontSize = 14.sp, color = Tema.grigio)
                contatti.forEachIndexed { k, (nome, numero) ->
                    Row(Modifier.fillMaxWidth().clickable { contatto = k }, verticalAlignment = Alignment.CenterVertically) {
                        RadioButton(selected = contatto == k, onClick = { contatto = k })
                        Column { Text(nome, fontSize = 16.sp); Text(numero, fontSize = 13.sp, color = Tema.grigio) }
                    }
                }
                TextButton(onClick = impostazioni) { Text("Contatti nelle impostazioni", fontSize = 14.sp) }
            }
            if (modo != "ufficio") OutlinedTextField(messaggio, { messaggio = it }, label = { Text("Messaggio (facoltativo)") },
                placeholder = { Text("es. manca la ricevuta del taxi del 02/12") }, modifier = Modifier.fillMaxWidth())
            if (occupato.isNotEmpty()) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                CircularProgressIndicator(Modifier.size(22.dp)); Text(occupato, fontSize = 15.sp)
            }
            if (errore.isNotEmpty()) Text(errore, fontSize = 15.sp, color = Tema.avviso)
        }
        Column(Modifier.fillMaxWidth().background(Color.White).padding(16.dp)) {
            Button(
                onClick = { if (modo == "ufficio") conferma = true else mandaPdf() },
                enabled = occupato.isEmpty() && (modo != "ufficio" || ufficioPossibile),
                modifier = Modifier.fillMaxWidth().height(56.dp), shape = RoundedCornerShape(14.dp),
            ) { Text(when (modo) { "ufficio" -> "Invia la nota spese"; "email" -> "Prepara la mail"; else -> "Apri WhatsApp" }, fontSize = 17.sp) }
        }
    }
}

private fun Modifier.clip14() = this.clip(RoundedCornerShape(14.dp))
