package it.fis.notespese

import android.app.DatePickerDialog
import android.graphics.Bitmap
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.rememberTransformableState
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.foundation.BorderStroke
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

val ARANCIO = Color(0xFFE8892B)
val VERDE_QR = Color(0xFF1E5E2E)

/** Pagine dell'app (la pila dà il «torna indietro»). */
sealed interface Schermo {
    data object Trasferte : Schermo
    data class Trasferta(val uuid: String) : Schermo
    data class Elenco(val trasferta: String) : Schermo
    class Spesa(val editor: EditorSpesa) : Schermo
    class Foto(val editor: EditorSpesa, val indice: Int) : Schermo
    data class Percorsi(val trasferta: String, val modificabile: Boolean) : Schermo
    class Percorso(val editor: EditorPercorso) : Schermo
    class Mappa(val editor: EditorPercorso, val campo: String, val iniziale: Indirizzo? = null) : Schermo
    data class Nota(val trasferta: String, val titolo: String) : Schermo
    data class Anteprima(val trasferta: String, val titolo: String, val file: String) : Schermo
    data class Invio(val trasferta: String, val titolo: String) : Schermo
    data object Rimborsi : Schermo
    data object DaAssegnare : Schermo
    data class NuovaTrasferta(val uuid: String) : Schermo
    data object Commesse : Schermo
    data class Commessa(val uuid: String) : Schermo
    data object Impostazioni : Schermo
}

/** Foto di una spesa: già allegata (con UUID) o appena fatta. */
data class FotoSpesa(val file: String, val uuid: String = "", val nuova: FotoNuova? = null, val testoLetto: String = "") {
    /** Testo letto dalla foto (per controllarlo o mandarlo a chi segue il programma). */
    val testo get() = nuova?.testo ?: testoLetto
}

/** La spesa in modifica: i campi come testo, le foto, cosa è da controllare. */
class EditorSpesa(campi: Map<String, String>, foto: List<FotoSpesa>, val modificabile: Boolean) {
    var campi by mutableStateOf(campi)
    val foto = mutableStateListOf<FotoSpesa>().apply { addAll(foto) }
    var marche by mutableStateOf(campi["marche"].orEmpty().split(',').filter { it.isNotBlank() }.toSet())
    var dalQr by mutableStateOf(campi["dal_qr"].orEmpty().split(',').filter { it.isNotBlank() }.toSet())
    var errore by mutableStateOf(campi["avviso"].orEmpty())
    val nuova get() = campi["uuid"].isNullOrEmpty()

    /** Il cambio l'hai scritto tu: non si cambia più da solo. */
    var cambioAMano by mutableStateOf(false)

    fun metti(k: String, v: String) {
        campi = campi + (k to v)
        marche = marche - k
        errore = ""
        if (k == "cambio") cambioAMano = true
    }

    /**
     * Cambio proposto per valuta e data; se non è quello ufficiale del giorno
     * (BYN, RUB) lo si chiede alla banca centrale e si propone quello (come sul PC).
     */
    suspend fun proponiCambio() {
        if (cambioAMano) return
        val v = campi["valuta"].orEmpty()
        val d = campi["data"].orEmpty()
        fun applica(r: Map<String, String>) {
            if (cambioAMano || campi["valuta"] != v || campi["data"] != d) return
            campi = campi + ("cambio" to r["cambio"].orEmpty()) + ("nota_cambio" to r["nota"].orEmpty())
            marche = if (r["controlla"] == "1") marche + "cambio" else marche - "cambio"
        }
        val r = Nucleo.esegui("cambio", "valuta" to v, "data" to d).map { Nucleo.campi(it) }.getOrNull() ?: return
        applica(r)
        val url = r["scarica"].orEmpty()
        if (url.isNotEmpty() && Cambi.ricevi(url)) {
            Nucleo.esegui("cambio", "valuta" to v, "data" to d).map { Nucleo.campi(it) }.getOrNull()?.let { applica(it) }
        }
    }

    companion object {
        /** Spesa salvata: campi e foto dalla libreria comune. */
        fun apri(uuid: String): Result<EditorSpesa> = Nucleo.esegui("spesa", "uuid" to uuid).map { t ->
            val righe = t.lines().filter { it.isNotBlank() }
            val campi = Nucleo.campi(righe.first())
            val foto = righe.drop(1).map { Nucleo.campi(it) }.map { FotoSpesa(it["file"].orEmpty(), it["foto"].orEmpty(), testoLetto = it["testo"].orEmpty()) }
            EditorSpesa(campi, foto, campi["modificabile"] == "1")
        }
    }
}

/** Scelte dei campi a tendina: (valore, nome). */
data class Opzioni(val categorie: List<Pair<String, String>>, val valute: List<Pair<String, String>>, val pagamenti: List<Pair<String, String>>) {
    companion object {
        fun carica(): Opzioni {
            val righe = Nucleo.esegui("opzioni").getOrDefault("").lines().filter { it.isNotBlank() }.map { Nucleo.campi(it) }
            fun di(tipo: String) = righe.filter { it["tipo"] == tipo }.map { it["valore"].orEmpty() to it["nome"].orEmpty() }
            return Opzioni(di("categoria"), di("valuta"), di("pagamento"))
        }
    }
}

@Composable
fun BarraIndietro(titolo: String, sotto: String = "", indietro: () -> Unit) = BarraApp(titolo, sotto, indietro)

/** Menu dei tre puntini (uguale in tutte le pagine): va a una pagina principale. */
object MenuApp { var vai: (Schermo) -> Unit = {} }

/** Barra in alto come nel prototipo: indietro, titolo, sottotitolo, tre puntini. */
@Composable
fun BarraApp(titolo: String, sotto: String = "", indietro: (() -> Unit)? = null, testoIndietro: String = "") {
    var aperto by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().background(Tema.blu).heightIn(min = 56.dp).padding(start = 4.dp, end = 8.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically) {
        if (indietro != null) Row(
            Modifier.heightIn(min = 48.dp).widthIn(min = 48.dp).clip(RoundedCornerShape(24.dp)).clickable { indietro() }.padding(start = 4.dp, end = 6.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Center,
        ) {
            Icon(Icone.indietro, if (testoIndietro.isEmpty()) "Indietro" else "Tutte le $testoIndietro".lowercase(), tint = Color.White, modifier = Modifier.size(24.dp))
            if (testoIndietro.isNotEmpty()) Text(testoIndietro, color = Color.White, fontSize = 19.sp)
        }
        Column(Modifier.weight(1f).padding(start = 6.dp)) {
            Text(titolo, color = Color.White, fontSize = 22.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (sotto.isNotEmpty()) Text(sotto, color = Color(0xFFD6E4F5), fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Box {
            IconButton(onClick = { aperto = true }, modifier = Modifier.size(48.dp)) { Icon(Icone.menu, "Menu", tint = Color.White, modifier = Modifier.size(24.dp)) }
            DropdownMenu(expanded = aperto, onDismissRequest = { aperto = false }, modifier = Modifier.width(220.dp).background(Color.White)) {
                listOf("Trasferte" to Schermo.Trasferte, "Rimborsi" to Schermo.Rimborsi, "Commesse" to Schermo.Commesse, "Impostazioni" to Schermo.Impostazioni).forEach { (n, s) ->
                    DropdownMenuItem(text = { Text(n, fontSize = 20.sp, color = Tema.testo) }, onClick = { aperto = false; MenuApp.vai(s) }, modifier = Modifier.height(48.dp))
                }
            }
        }
    }
}

// ----------------------------------------------------------------------
// Trasferta: riassunto, nuovo scontrino, spesa senza scontrino
// ----------------------------------------------------------------------

@Composable
fun SchermataTrasferta(uuid: String, vai: (Schermo) -> Unit, indietro: () -> Unit) {
    val contesto = LocalContext.current
    val scope = rememberCoroutineScope()
    var t by remember { mutableStateOf(emptyMap<String, String>()) }
    var lettura by remember { mutableStateOf("") }
    var errore by remember { mutableStateOf("") }
    var qr by remember { mutableStateOf("") }
    LaunchedEffect(uuid, Avvio.versioneDati) { t = Nucleo.esegui("trasferta", "uuid" to uuid).map { Nucleo.campi(it) }.getOrDefault(emptyMap()) }

    val scatta = rememberScatto(pronta = { f ->
        scope.launch {
            lettura = if (Foto.cirillico(t["paese"].orEmpty())) "Leggo lo scontrino (anche il cirillico, qualche secondo)…" else "Leggo lo scontrino…"
            val r = runCatching {
                val pronta = Foto.prepara(contesto, f)
                val testo = Foto.leggiTesto(contesto, pronta, t["paese"].orEmpty())
                val nuova = Nucleo.esegui("nuova_spesa", "trasferta" to uuid).getOrThrow()
                val campi = Nucleo.campi(nuova) + mapOf("qr" to qr, "testo" to testo, "file" to pronta.absolutePath)
                val letti = withContext(Dispatchers.IO) { Nucleo.esegui("leggi_scontrino", *campi.toList().toTypedArray()) }.getOrThrow()
                val c = Nucleo.campi(letti)
                EditorSpesa(c, listOf(FotoSpesa(pronta.absolutePath, nuova = FotoNuova(pronta.absolutePath, testo, c["qr_letto"].orEmpty()))), true)
            }
            lettura = ""
            r.onSuccess { vai(Schermo.Spesa(it)) }.onFailure { errore = it.message ?: "lettura non riuscita" }
        }
    }, annullato = { lettura = "" })

    // di base si parte dalla foto; il QR solo se lo scegli tu (scontrino che lo ha)
    fun nuovoScontrino(conQr: Boolean = false) {
        errore = ""
        scope.launch {
            qr = ""
            if (conQr) {
                lettura = "1 · Inquadra il QR dello scontrino (se non si legge, chiudi)"
                qr = Foto.inquadraQr(contesto)
            }
            lettura = (if (conQr) "2 · " else "") + "Fotografa lo scontrino: i bordi si trovano da soli, correggi gli angoli se serve"
            scatta()
        }
    }

    val titolo = "${t["commessa"].orEmpty()} - ${t["luogo"].orEmpty().ifBlank { t["paese"].orEmpty() }}"
    val aperta = t["modificabile"] == "1"
    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding()) {
        BarraApp(titolo, "${breve(t["dal"].orEmpty())} – ${t["al"].orEmpty().ifBlank { "in corso" }.let { if (it == "in corso") it else breve(it) }}", indietro, testoIndietro = "Trasferte")
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Card(shape = RoundedCornerShape(16.dp), colors = CardDefaults.cardColors(containerColor = Color.White), elevation = CardDefaults.cardElevation(1.dp), modifier = Modifier.fillMaxWidth()) {
                Column(Modifier.padding(horizontal = 16.dp, vertical = 14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Row(verticalAlignment = Alignment.Top) {
                        Text(buildAnnotatedString { append("Commessa "); withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(t["commessa"].orEmpty()) } },
                            fontSize = 18.sp, color = GRIGIO_SCURO, modifier = Modifier.weight(1f))
                        if (aperta) OutlinedButton(onClick = { vai(Schermo.NuovaTrasferta(uuid)) }, modifier = Modifier.height(36.dp), contentPadding = PaddingValues(horizontal = 12.dp),
                            shape = RoundedCornerShape(10.dp), border = BorderStroke(1.dp, Tema.blu)) { Text("Modifica", fontSize = 14.sp, fontWeight = FontWeight.Medium, color = Tema.blu) }
                    }
                    Text(buildAnnotatedString { append("${t["spese"].orEmpty()} spese · "); withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = Tema.testo)) { append(t["totale"].orEmpty()) } },
                        fontSize = 17.sp, color = Tema.grigio)
                    if (t["stato"].orEmpty().isNotEmpty()) Text("Nota spese: ${t["stato"]}" + if (t["motivo"].isNullOrBlank()) "" else " – ${t["motivo"]}",
                        fontSize = 15.sp, color = if (t["stato"] == "Respinta") Tema.avviso else Color(0xFF1B3F66))
                }
            }
            if (lettura.isNotEmpty()) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    CircularProgressIndicator(Modifier.size(28.dp))
                    Text(lettura, fontSize = 16.sp)
                }
            }
            if (errore.isNotEmpty()) Text(errore, color = Tema.avviso, fontSize = 15.sp)
            if (aperta) {
                // altezza e spazi calcolati perché le tre righe stiano tutte dentro
                Button(onClick = { nuovoScontrino() }, enabled = lettura.isEmpty(), modifier = Modifier.fillMaxWidth().heightIn(min = 136.dp),
                    shape = RoundedCornerShape(20.dp), contentPadding = PaddingValues(horizontal = 16.dp, vertical = 14.dp)) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Icon(Icone.fotocamera, null, tint = Color.White, modifier = Modifier.size(42.dp))
                        Text("Nuovo scontrino", fontSize = 22.sp, fontWeight = FontWeight.Medium)
                        Text("foto dello scontrino", fontSize = 14.sp, color = Color(0xFFD6E4F5))
                    }
                }
                OutlinedButton(onClick = { nuovoScontrino(conQr = true) }, enabled = lettura.isEmpty(), modifier = Modifier.fillMaxWidth().height(56.dp),
                    shape = RoundedCornerShape(14.dp), border = BorderStroke(1.dp, Tema.blu), colors = ButtonDefaults.outlinedButtonColors(containerColor = Color.White)) {
                    Text("Scontrino con QR-code: prima il QR, poi la foto", fontSize = 16.sp, color = Tema.blu)
                }
                OutlinedButton(
                    onClick = {
                        Nucleo.esegui("nuova_spesa", "trasferta" to uuid)
                            .onSuccess { vai(Schermo.Spesa(EditorSpesa(Nucleo.campi(it), emptyList(), true))) }
                            .onFailure { errore = it.message ?: "" }
                    },
                    modifier = Modifier.fillMaxWidth().height(81.dp), shape = RoundedCornerShape(16.dp), border = BorderStroke(2.dp, Tema.blu),
                    colors = ButtonDefaults.outlinedButtonColors(containerColor = Color.White),
                ) { Text("Spesa senza scontrino", fontSize = 22.sp, fontWeight = FontWeight.Medium, color = Tema.blu) }
                OutlinedButton(
                    onClick = {
                        Nucleo.esegui("nuovo_percorso", "trasferta" to uuid)
                            .onSuccess { vai(Schermo.Percorso(EditorPercorso(Nucleo.campi(it)))) }
                            .onFailure { errore = it.message ?: "" }
                    },
                    modifier = Modifier.fillMaxWidth().height(72.dp), shape = RoundedCornerShape(16.dp), border = BorderStroke(2.dp, Color(0xFF8E6FC0)),
                    colors = ButtonDefaults.outlinedButtonColors(containerColor = Color.White),
                ) {
                    Icon(Icone.auto, null, tint = Color(0xFF5E3F96), modifier = Modifier.size(30.dp))
                    Spacer(Modifier.width(10.dp))
                    Text("Percorso in auto", fontSize = 21.sp, fontWeight = FontWeight.Medium, color = Color(0xFF5E3F96))
                }
            } else if (t["chiusa"] == "1") {
                Text("Trasferta chiusa senza nota spese.", fontSize = 15.sp, color = Color(0xFF1B3F66))
                OutlinedButton(onClick = {
                    Nucleo.esegui("riapri_trasferta", "uuid" to uuid).onSuccess { Avvio.versioneDati++ }.onFailure { errore = it.message ?: "" }
                }, modifier = Modifier.fillMaxWidth().height(52.dp), shape = RoundedCornerShape(14.dp), border = BorderStroke(1.dp, Tema.blu)) {
                    Text("Riapri la trasferta", fontSize = 17.sp, color = Tema.blu)
                }
            } else if (t.isNotEmpty()) {
                Text("Nota spese inviata o trasferta chiusa: le spese si possono solo guardare.", fontSize = 15.sp, color = Color(0xFF1B3F66))
            }
            // nessuna spesa né percorso (es. creata dal PC solo per il foglio ore): si chiude senza nota
            if (aperta && t["spese"] == "0" && t["percorsi"] == "0") {
                var chiedi by remember { mutableStateOf(false) }
                OutlinedButton(onClick = { chiedi = true }, modifier = Modifier.fillMaxWidth().height(52.dp), shape = RoundedCornerShape(14.dp),
                    border = BorderStroke(1.dp, Color(0xFFB9C0C8)), colors = ButtonDefaults.outlinedButtonColors(containerColor = Color.White)) {
                    Text("Chiudi senza spese", fontSize = 17.sp, color = Tema.testo)
                }
                if (chiedi) AlertDialog(
                    onDismissRequest = { chiedi = false },
                    title = { Text("Chiudere la trasferta senza spese?") },
                    text = { Text("Non ha spese né percorsi: si chiude senza mandare la nota spese e passa tra le «chiuse senza spese». Se serve, la riapri.") },
                    confirmButton = { TextButton(onClick = {
                        chiedi = false
                        Nucleo.esegui("chiudi_senza_spese", "uuid" to uuid).onSuccess { Avvio.versioneDati++; indietro() }.onFailure { errore = it.message ?: "" }
                    }) { Text("Chiudi") } },
                    dismissButton = { TextButton(onClick = { chiedi = false }) { Text("Annulla") } },
                )
            }
            Column(Modifier.padding(top = 6.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                VoceElenco("Spese della trasferta (${t["spese"].orEmpty()})") { vai(Schermo.Elenco(uuid)) }
                VoceElenco("Percorsi in auto (${t["percorsi"].orEmpty()})") { vai(Schermo.Percorsi(uuid, aperta)) }
                VoceElenco("Nota spese") { vai(Schermo.Nota(uuid, titolo)) }
            }
        }
    }
}

/** Riga che porta a un'altra pagina (bordo grigio, freccia blu), come nel prototipo. */
@Composable
fun VoceElenco(testo: String, apri: () -> Unit) {
    OutlinedButton(onClick = apri, modifier = Modifier.fillMaxWidth().height(56.dp), shape = RoundedCornerShape(14.dp),
        border = BorderStroke(1.dp, Color(0xFFB9C0C8)), colors = ButtonDefaults.outlinedButtonColors(containerColor = Color.White),
        contentPadding = PaddingValues(horizontal = 16.dp)) {
        Text(testo, fontSize = 20.sp, color = Tema.testo, modifier = Modifier.weight(1f))
        Icon(Icone.avanti, null, tint = Tema.blu, modifier = Modifier.size(22.dp))
    }
}

/** 30/11/2026 → 30/11 */
fun breve(d: String) = if (d.length >= 5) d.take(5) else d

/** 30/11/2026 → «Lun 30/11» */
fun giornoTitolo(d: String): String {
    val p = d.split('/').mapNotNull { it.toIntOrNull() }
    if (p.size != 3) return d
    val c = java.util.Calendar.getInstance().apply { set(p[2], p[1] - 1, p[0]) }
    val g = listOf("Dom", "Lun", "Mar", "Mer", "Gio", "Ven", "Sab")[c.get(java.util.Calendar.DAY_OF_WEEK) - 1]
    return "$g %02d/%02d".format(p[0], p[1])
}

val GRIGIO_SCURO = Color(0xFF3D444D)

// ----------------------------------------------------------------------
// Elenco delle spese, per giorno
// ----------------------------------------------------------------------

@Composable
fun SchermataElenco(trasferta: String, vai: (Schermo) -> Unit, indietro: () -> Unit) {
    var righe by remember { mutableStateOf(emptyList<Map<String, String>>()) }
    var errore by remember { mutableStateOf("") }
    LaunchedEffect(trasferta) {
        righe = Nucleo.esegui("spese", "trasferta" to trasferta).getOrDefault("").lines().filter { it.isNotBlank() }.map { Nucleo.campi(it) }
    }
    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding()) {
        BarraIndietro("Spese della trasferta", "${righe.size} spese", indietro)
        LazyColumn(Modifier.weight(1f).padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp), contentPadding = PaddingValues(vertical = 12.dp)) {
            item { Text(buildAnnotatedString { append("Importi in "); withStyle(SpanStyle(color = Tema.blu, fontWeight = FontWeight.Bold)) { append("blu") }; append(": anticipati da te, da rimborsare.") }, fontSize = 15.sp, color = GRIGIO_SCURO) }
            if (errore.isNotEmpty()) item { Text(errore, color = Tema.avviso) }
            if (righe.isEmpty()) item { Text("Nessuna spesa ancora.", fontSize = 16.sp, color = Tema.grigio) }
            righe.groupBy { it["data"].orEmpty() }.forEach { (giorno, spese) ->
                item(key = "g$giorno") { Text(giornoTitolo(giorno), fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Tema.blu, modifier = Modifier.padding(top = 10.dp, bottom = 2.dp)) }
                items(spese, key = { it["uuid"].orEmpty() }) { r ->
                    Card(shape = RoundedCornerShape(12.dp), colors = CardDefaults.cardColors(containerColor = Color.White), elevation = CardDefaults.cardElevation(1.dp), modifier = Modifier.fillMaxWidth()) {
                        Row(
                            Modifier.fillMaxWidth().clickable {
                                EditorSpesa.apri(r["uuid"].orEmpty()).onSuccess { vai(Schermo.Spesa(it)) }.onFailure { errore = it.message ?: "" }
                            }.padding(horizontal = 14.dp, vertical = 12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(Modifier.weight(1f)) {
                                Text(r["esercente"].orEmpty().ifBlank { "(senza nome)" }, fontSize = 19.sp, fontWeight = FontWeight.Medium)
                                val foto = r["foto"]?.toIntOrNull() ?: 0
                                Text(listOf(r["categoria"].orEmpty(), r["ora"].orEmpty().ifBlank { "--:--" }, if (foto == 0) "senza scontrino" else "$foto foto")
                                    .filter { it.isNotBlank() }.joinToString(" · "), fontSize = 14.sp, color = Tema.grigio)
                            }
                            Column(horizontalAlignment = Alignment.End) {
                                Text(r["importo"].orEmpty(), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = if (r["rimborso"] == "1") Tema.blu else Tema.testo)
                                if (r["euro"].orEmpty().isNotEmpty()) Text(r["euro"].orEmpty(), fontSize = 14.sp, color = if (r["rimborso"] == "1") Tema.blu else Tema.grigio)
                            }
                        }
                    }
                }
            }
        }
    }
}

// ----------------------------------------------------------------------
// Spesa: foto e campi (arancio = da controllare, verde = dal QR)
// ----------------------------------------------------------------------

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SchermataSpesa(e: EditorSpesa, opzioni: Opzioni, vai: (Schermo) -> Unit, indietro: () -> Unit) {
    val contesto = LocalContext.current
    val scope = rememberCoroutineScope()
    var occupato by remember { mutableStateOf(false) }
    var chiediElimina by remember { mutableStateOf(false) }
    val c = e.campi

    val altraFoto = rememberScatto(pronta = { f ->
        scope.launch {
            occupato = true
            runCatching {
                val pronta = Foto.prepara(contesto, f)
                val testo = Foto.leggiTesto(contesto, pronta, e.campi["paese"].orEmpty())
                e.foto.add(FotoSpesa(pronta.absolutePath, nuova = FotoNuova(pronta.absolutePath, testo, "")))
                // spesa nuova: si rileggono insieme tutte le foto (come sul PC),
                // così la ricevuta del POS completa lo scontrino (es. «EUR»)
                if (e.nuova) {
                    val nuove = e.foto.mapNotNull { it.nuova }
                    val campi = e.campi + mapOf(
                        "marche" to e.marche.joinToString(","),
                        "qr" to nuove.map { it.qr }.filter { it.isNotBlank() }.joinToString("\n"),
                        "testo" to nuove.joinToString("\n") { it.testo },
                        "file" to (nuove.firstOrNull()?.file ?: ""),
                    )
                    withContext(Dispatchers.IO) { Nucleo.esegui("leggi_scontrino", *campi.toList().toTypedArray()) }.onSuccess { t ->
                        val c = Nucleo.campi(t)
                        e.campi = c
                        e.marche = c["marche"].orEmpty().split(',').filter { it.isNotBlank() }.toSet()
                        e.dalQr = c["dal_qr"].orEmpty().split(',').filter { it.isNotBlank() }.toSet()
                    }
                }
                // ricevuta del POS: la spesa è pagata con la carta
                val r = Nucleo.campi(Nucleo.esegui("foto_aggiunta", "testo" to testo, "pagamento" to (e.campi["pagamento"] ?: "")).getOrDefault(""))
                r["pagamento"]?.let { p ->
                    e.campi = e.campi + ("pagamento" to p)
                    r["marca"]?.let { e.marche = e.marche + it }
                    e.errore = r["avviso"].orEmpty()
                }
            }.onFailure { e.errore = it.message ?: "foto non riuscita" }
            occupato = false
        }
    })

    fun cambiaValuta(v: String) {
        e.metti("valuta", v)
        e.cambioAMano = false
    }
    // spesa nuova: a ogni cambio di valuta o data si propone il cambio giusto
    LaunchedEffect(c["valuta"], c["data"]) { if (e.nuova && c["valuta"] != "EUR") e.proponiCambio() }

    fun salva() {
        occupato = true
        e.errore = ""
        scope.launch {
            val campi = e.campi.toList().toTypedArray()
            val salvata = withContext(Dispatchers.IO) { Nucleo.esegui("salva_spesa", *campi) }
            val uuid = salvata.map { Nucleo.campi(it)["uuid"].orEmpty() }.getOrElse {
                e.errore = it.message ?: "spesa non salvata"
                occupato = false
                return@launch
            }
            e.campi = e.campi + ("uuid" to uuid)
            val errori = mutableListOf<String>()
            for (f in e.foto.toList()) {
                val n = f.nuova ?: continue
                val r = withContext(Dispatchers.IO) { Nucleo.esegui("allega", "spesa" to uuid, "file" to n.file, "testo" to n.testo, "qr" to n.qr) }
                r.onSuccess {
                    val i = e.foto.indexOf(f)
                    if (i >= 0) e.foto[i] = FotoSpesa(f.file, Nucleo.campi(it)["uuid"].orEmpty(), testoLetto = n.testo)
                    File(n.file).delete()
                }.onFailure { errori.add(it.message ?: "foto non allegata") }
            }
            occupato = false
            if (errori.isEmpty()) indietro() else e.errore = "Spesa salvata, ma: " + errori.joinToString(" · ")
        }
    }

    if (chiediElimina) {
        AlertDialog(
            onDismissRequest = { chiediElimina = false },
            title = { Text("Cancellare la spesa?") },
            text = { Text("${c["esercente"].orEmpty()} del ${c["data"].orEmpty()}, con le sue foto.") },
            confirmButton = {
                TextButton(onClick = {
                    chiediElimina = false
                    Nucleo.esegui("elimina_spesa", "uuid" to c["uuid"].orEmpty()).onSuccess { indietro() }.onFailure { e.errore = it.message ?: "" }
                }) { Text("Cancella") }
            },
            dismissButton = { TextButton(onClick = { chiediElimina = false }) { Text("Annulla") } },
        )
    }

    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding().imePadding()) {
        BarraIndietro(if (e.nuova) "Nuova spesa" else "Spesa", if (c["origine"] == "foto") "dati letti dalla foto: controllali" else "", indietro)
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (!e.modificabile) Text("Nota spese inviata (o trasferta chiusa): la spesa non si modifica e non si cancella. Se l'ufficio la respinge, torna modificabile.",
                fontSize = 15.sp, color = Tema.testo, modifier = Modifier.fillMaxWidth().background(Color(0xFFE7F1FB), RoundedCornerShape(10.dp)).padding(12.dp))
            // ---- foto ----
            Text("Foto", fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Tema.grigio)
            LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                items(e.foto.size) { i ->
                    Miniatura(e.foto[i].file) { vai(Schermo.Foto(e, i)) }
                }
                if (e.modificabile) item {
                    Box(
                        Modifier.size(84.dp).clip(RoundedCornerShape(10.dp)).border(1.dp, Tema.blu, RoundedCornerShape(10.dp)).background(Color.White)
                            .clickable(enabled = !occupato) { altraFoto() },
                        contentAlignment = Alignment.Center,
                    ) {
                        Column(horizontalAlignment = Alignment.CenterHorizontally) {
                            Icon(Icons.Filled.Add, null, tint = Tema.blu)
                            Text("Foto", color = Tema.blu, fontSize = 14.sp)
                        }
                    }
                }
            }
            // ---- campi ----
            val ro = !e.modificabile
            CampoData(e, "data", "Data", ro)
            CampoTesto(e, "ora", "Ora", "hh:mm", KeyboardType.Number, ro)
            CampoTesto(e, "esercente", "Esercente", "Nome del locale", KeyboardType.Text, ro)
            CampoScelta(e, "categoria", "Categoria", opzioni.categorie, ro) { e.metti("categoria", it) }
            CampoTesto(e, "importo", "Importo", "es. 12,50", KeyboardType.Decimal, ro)
            CampoScelta(e, "valuta", "Valuta", opzioni.valute, ro) { cambiaValuta(it) }
            if (c["valuta"] != "EUR") CampoTesto(e, "cambio", "Cambio: euro per 1 ${c["valuta"].orEmpty()}", "es. 0,3012", KeyboardType.Decimal, ro, nota = c["nota_cambio"].orEmpty())
            CampoScelta(e, "pagamento", "Pagamento", opzioni.pagamenti, ro) { e.metti("pagamento", it) }
            CampoTesto(e, "persone", "Persone", "1", KeyboardType.Number, ro)
            CampoTesto(e, "note", "Note", "", KeyboardType.Text, ro)
            if (e.modificabile && !e.nuova) OutlinedButton(onClick = { chiediElimina = true }, modifier = Modifier.fillMaxWidth().height(52.dp), shape = RoundedCornerShape(14.dp)) {
                Icon(Icone.cestino, null, tint = Tema.grigio, modifier = Modifier.size(20.dp))
                Spacer(Modifier.width(8.dp))
                Text("Cancella la spesa", color = Tema.testo, fontSize = 16.sp)
            }
        }
        Column(Modifier.fillMaxWidth().background(Color.White).padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (e.errore.isNotEmpty()) Text(e.errore, color = Tema.avviso, fontSize = 15.sp)
            if (e.modificabile) {
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (e.marche.isNotEmpty()) OutlinedButton(onClick = { e.marche = emptySet() }, modifier = Modifier.weight(1f).height(56.dp), shape = RoundedCornerShape(14.dp),
                        border = BorderStroke(2.dp, ARANCIO), colors = ButtonDefaults.outlinedButtonColors(containerColor = Color(0xFFFFF1E0))) {
                        Text("Controllati tutti", fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Color(0xFF8A3F00))
                    }
                    Button(onClick = { salva() }, enabled = !occupato, modifier = Modifier.weight(1f).height(56.dp), shape = RoundedCornerShape(14.dp)) {
                        Text(if (occupato) "Attendi…" else "Salva", fontSize = 22.sp, fontWeight = FontWeight.Medium)
                    }
                }
            }
        }
    }
}

/** Etichetta del campo, con «dal QR» o «da controllare · ok». */
@Composable
private fun Etichetta(e: EditorSpesa, k: String, testo: String) {
    Row(Modifier.fillMaxWidth().heightIn(min = 28.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(testo, fontSize = 14.sp, fontWeight = FontWeight.Medium, color = GRIGIO_SCURO, modifier = Modifier.weight(1f))
        if (k in e.dalQr && k !in e.marche) Text("dal QR", fontSize = 13.sp, fontWeight = FontWeight.Medium, color = Color(0xFF1E5E2E),
            modifier = Modifier.background(Color(0xFFE5F4E4), RoundedCornerShape(6.dp)).padding(horizontal = 8.dp, vertical = 2.dp))
        if (k in e.marche) {
            Text(if (k == "data" && e.campi["origine"] != "foto") "oggi? controlla" else "da controllare", fontSize = 13.sp, fontWeight = FontWeight.Medium, color = Color(0xFF8A3F00),
                modifier = Modifier.background(Color(0xFFFFF1E0), RoundedCornerShape(6.dp)).padding(horizontal = 8.dp, vertical = 2.dp))
            OutlinedButton(onClick = { e.marche = e.marche - k }, contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp), modifier = Modifier.height(32.dp),
                shape = RoundedCornerShape(8.dp), border = BorderStroke(1.dp, ARANCIO)) { Text("ok", fontSize = 14.sp, fontWeight = FontWeight.Bold, color = Color(0xFF8A3F00)) }
        }
    }
}

@Composable
private fun bordo(e: EditorSpesa, k: String) = if (k in e.marche)
    OutlinedTextFieldDefaults.colors(focusedBorderColor = ARANCIO, unfocusedBorderColor = ARANCIO)
else OutlinedTextFieldDefaults.colors()

@Composable
private fun CampoTesto(e: EditorSpesa, k: String, etichetta: String, suggerimento: String, tastiera: KeyboardType, soloLettura: Boolean, nota: String = "") {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Etichetta(e, k, etichetta)
        OutlinedTextField(
            value = e.campi[k].orEmpty(), onValueChange = { e.metti(k, it) }, readOnly = soloLettura, singleLine = k != "note",
            placeholder = { Text(suggerimento) }, keyboardOptions = KeyboardOptions(keyboardType = tastiera),
            colors = bordo(e, k), modifier = Modifier.fillMaxWidth(), textStyle = LocalTextStyle.current.copy(fontSize = 20.sp), shape = RoundedCornerShape(10.dp),
        )
        if (nota.isNotEmpty()) Text(nota, fontSize = 13.sp, color = Tema.grigio)
    }
}

@Composable
private fun CampoData(e: EditorSpesa, k: String, etichetta: String, soloLettura: Boolean) {
    val contesto = LocalContext.current
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Etichetta(e, k, etichetta)
        OutlinedButton(
            onClick = {
                if (soloLettura) return@OutlinedButton
                val p = e.campi[k].orEmpty().split('/').mapNotNull { it.toIntOrNull() }
                val oggi = java.util.Calendar.getInstance()
                val (g, m, a) = if (p.size == 3) Triple(p[0], p[1] - 1, p[2]) else Triple(oggi.get(5), oggi.get(2), oggi.get(1))
                DatePickerDialog(contesto, { _, aa, mm, gg -> e.metti(k, "%02d/%02d/%04d".format(gg, mm + 1, aa)) }, a, m, g).apply {
                    datePicker.maxDate = System.currentTimeMillis()
                }.show()
            },
            modifier = Modifier.fillMaxWidth().height(56.dp), shape = RoundedCornerShape(10.dp), contentPadding = PaddingValues(horizontal = 14.dp),
            border = androidx.compose.foundation.BorderStroke(if (k in e.marche) 2.dp else 1.dp, if (k in e.marche) ARANCIO else Color(0xFFB9C0C8)),
            colors = ButtonDefaults.outlinedButtonColors(containerColor = Color.White),
        ) {
            Text(e.campi[k].orEmpty().ifBlank { "scegli il giorno" }, fontSize = 22.sp, color = Tema.testo, modifier = Modifier.weight(1f))
            Icon(Icone.calendario, "Scegli il giorno", tint = Tema.blu, modifier = Modifier.size(22.dp))
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun CampoScelta(e: EditorSpesa, k: String, etichetta: String, scelte: List<Pair<String, String>>, soloLettura: Boolean, cambia: (String) -> Unit) {
    var aperto by remember { mutableStateOf(false) }
    val attuale = scelte.firstOrNull { it.first == e.campi[k] }?.second ?: e.campi[k].orEmpty()
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Etichetta(e, k, etichetta)
        ExposedDropdownMenuBox(expanded = aperto, onExpandedChange = { if (!soloLettura) aperto = it }) {
            OutlinedTextField(
                value = attuale, onValueChange = {}, readOnly = true, singleLine = true,
                placeholder = { Text("scegli") },
                trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(expanded = aperto) },
                colors = bordo(e, k), textStyle = LocalTextStyle.current.copy(fontSize = 20.sp), shape = RoundedCornerShape(10.dp),
                modifier = Modifier.fillMaxWidth().menuAnchor(MenuAnchorType.PrimaryNotEditable),
            )
            ExposedDropdownMenu(expanded = aperto, onDismissRequest = { aperto = false }) {
                scelte.forEach { (v, nome) ->
                    DropdownMenuItem(text = { Text(nome, fontSize = 17.sp) }, onClick = { aperto = false; cambia(v) })
                }
            }
        }
    }
}

@Composable
private fun Miniatura(file: String, apri: () -> Unit) {
    val bmp by produceState<Bitmap?>(null, file) { value = withContext(Dispatchers.IO) { Foto.carica(file, 300) } }
    Box(Modifier.size(84.dp).clip(RoundedCornerShape(10.dp)).background(Color(0xFFE3E7EC)).clickable { apri() }, contentAlignment = Alignment.Center) {
        val b = bmp
        if (b != null) Image(b.asImageBitmap(), "Foto dello scontrino", contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        else Text("foto", fontSize = 13.sp, color = Tema.grigio)
    }
}

// ----------------------------------------------------------------------
// Foto a schermo intero: due dita per ingrandire
// ----------------------------------------------------------------------

@Composable
fun SchermataFoto(e: EditorSpesa, inizio: Int, indietro: () -> Unit) {
    var i by remember { mutableIntStateOf(inizio) }
    var scala by remember { mutableFloatStateOf(1f) }
    var spostamento by remember { mutableStateOf(androidx.compose.ui.geometry.Offset.Zero) }
    var giro by remember { mutableFloatStateOf(0f) }
    var chiedi by remember { mutableStateOf(false) }
    var mostraTesto by remember { mutableStateOf(false) }
    val appunti = androidx.compose.ui.platform.LocalClipboardManager.current
    val f = e.foto.getOrNull(i)
    if (f == null) { LaunchedEffect(Unit) { indietro() }; return }
    val bmp by produceState<Bitmap?>(null, f.file) { value = withContext(Dispatchers.IO) { Foto.carica(f.file) } }
    val stato = rememberTransformableState { z, p, _ -> scala = (scala * z).coerceIn(1f, 6f); spostamento += p }

    if (chiedi) {
        AlertDialog(
            onDismissRequest = { chiedi = false },
            title = { Text("Togliere questa foto?") },
            confirmButton = {
                TextButton(onClick = {
                    chiedi = false
                    val ok = if (f.uuid.isNotEmpty()) Nucleo.esegui("elimina_foto", "uuid" to f.uuid).isSuccess else { File(f.file).delete(); true }
                    if (ok) { e.foto.removeAt(i); indietro() }
                }) { Text("Togli") }
            },
            dismissButton = { TextButton(onClick = { chiedi = false }) { Text("Annulla") } },
        )
    }

    if (mostraTesto) {
        AlertDialog(
            onDismissRequest = { mostraTesto = false },
            title = { Text("Testo letto dalla foto") },
            text = {
                Column(Modifier.heightIn(max = 420.dp).verticalScroll(rememberScrollState())) {
                    androidx.compose.foundation.text.selection.SelectionContainer {
                        Text(f.testo.ifBlank { "(nessun testo letto)" }, fontSize = 14.sp, fontFamily = androidx.compose.ui.text.font.FontFamily.Monospace)
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { appunti.setText(androidx.compose.ui.text.AnnotatedString(f.testo)); mostraTesto = false }) { Text("Copia") }
            },
            dismissButton = { TextButton(onClick = { mostraTesto = false }) { Text("Chiudi") } },
        )
    }

    Column(Modifier.fillMaxSize().background(Color.Black).systemBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = indietro) { Icon(Icons.Filled.Close, "Chiudi la foto", tint = Color.White) }
            Text("Foto ${i + 1} di ${e.foto.size}", color = Color.White, fontSize = 17.sp, modifier = Modifier.weight(1f))
        }
        Box(Modifier.weight(1f).fillMaxWidth().transformable(stato), contentAlignment = Alignment.Center) {
            val b = bmp
            if (b != null) Image(
                b.asImageBitmap(), "Foto dello scontrino",
                modifier = Modifier.fillMaxSize().graphicsLayer(scaleX = scala, scaleY = scala, translationX = spostamento.x, translationY = spostamento.y, rotationZ = giro),
            )
        }
        Text("Due dita per ingrandire e spostare", color = Color(0xFFB0B8C2), fontSize = 14.sp, modifier = Modifier.padding(horizontal = 16.dp))
        Row(Modifier.fillMaxWidth().padding(12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (e.foto.size > 1) {
                OutlinedButton(onClick = { i = (i - 1 + e.foto.size) % e.foto.size; scala = 1f; spostamento = androidx.compose.ui.geometry.Offset.Zero }) { Text("Prima", color = Color.White) }
                OutlinedButton(onClick = { i = (i + 1) % e.foto.size; scala = 1f; spostamento = androidx.compose.ui.geometry.Offset.Zero }) { Text("Dopo", color = Color.White) }
            }
            OutlinedButton(onClick = { giro = (giro + 90f) % 360f }) { Text("Ruota", color = Color.White) }
            OutlinedButton(onClick = { mostraTesto = true }) { Text("Testo", color = Color.White) }
            Spacer(Modifier.weight(1f))
            if (e.modificabile) OutlinedButton(onClick = { chiedi = true }) { Text("Togli", color = Color(0xFFFFC38A)) }
        }
    }
}
