package it.fis.notespese

import androidx.activity.enableEdgeToEdge

import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.clickable
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.filled.Edit
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning

/** Colori del prototipo approvato. */
object Tema {
    val blu = Color(0xFF1F5FA8)
    val sfondo = Color(0xFFF3F5F8)
    val grigio = Color(0xFF5B6470)
    val testo = Color(0xFF1B1F24)
    val avviso = Color(0xFF8A5300)
    val ok = Color(0xFF1E5E2E)
}

class MainActivity : ComponentActivity() {
    override fun onNewIntent(intent: android.content.Intent) {
        super.onNewIntent(intent)
        if (intent.getBooleanExtra("da_assegnare", false)) Avvio.apriDaAssegnare = true
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        // barra in alto (ora, batteria) trasparente con le icone scure: si leggono sullo sfondo chiaro
        enableEdgeToEdge(
            statusBarStyle = androidx.activity.SystemBarStyle.light(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT),
            navigationBarStyle = androidx.activity.SystemBarStyle.light(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        Nucleo.apri(this)
        // aperta toccando la notifica «Da assegnare»
        if (intent?.getBooleanExtra("da_assegnare", false) == true) Avvio.apriDaAssegnare = true
        setContent {
            MaterialTheme(colorScheme = lightColorScheme(primary = Tema.blu, background = Tema.sfondo), typography = caratteri()) {
                App()
            }
        }
    }
}

/** Caratteri come nel prototipo: Roboto senza la spaziatura larga di Material. */
fun caratteri(): androidx.compose.material3.Typography {
    val t = androidx.compose.material3.Typography()
    fun s(x: androidx.compose.ui.text.TextStyle) = x.copy(letterSpacing = 0.sp)
    return t.copy(
        displayLarge = s(t.displayLarge), displayMedium = s(t.displayMedium), displaySmall = s(t.displaySmall),
        headlineLarge = s(t.headlineLarge), headlineMedium = s(t.headlineMedium), headlineSmall = s(t.headlineSmall),
        titleLarge = s(t.titleLarge), titleMedium = s(t.titleMedium), titleSmall = s(t.titleSmall),
        bodyLarge = s(t.bodyLarge), bodyMedium = s(t.bodyMedium), bodySmall = s(t.bodySmall),
        labelLarge = s(t.labelLarge), labelMedium = s(t.labelMedium), labelSmall = s(t.labelSmall),
    )
}

/** Cose da fare una volta per apertura dell'app. */
object Avvio {
    var sincronizzato = false
    /** Aprire subito «Da assegnare» (dalla notifica). */
    var apriDaAssegnare by mutableStateOf(false)
    var sincronizzando by mutableStateOf(false)
    var esitoSincro by mutableStateOf("")
    /** Cresce dopo ogni sincronizzazione: le pagine rileggono i dati. */
    var versioneDati by mutableIntStateOf(0)
    /** ID del telefono se l'ufficio lo ha bloccato (dati già cancellati). */
    var bloccato by mutableStateOf("")
    /** Esito di una sincronizzazione: se è «bloccato» lo segna. */
    fun esito(r: Result<String>): String = r.also { versioneDati++ }.fold({ "Sincronizzato: $it" }, {
        val m = it.message.orEmpty()
        if (m.startsWith("bloccato:")) { bloccato = m.removePrefix("bloccato:"); "" } else "Non sincronizzato: $m"
    })
}

/** Una trasferta come arriva dalla libreria comune. */
data class Trasferta(
    val uuid: String, val commessa: String, val luogo: String, val paese: String,
    val dal: String, val al: String, val stato: String, val nSpese: Int,
    val totale: Long, val statoServer: String, val cliente: String,
) {
    /** Nota spese inviata (e non respinta): non si modifica più. */
    val inviata get() = statoServer.isNotEmpty() && statoServer != "Respinta"
    val modificabile get() = !inviata && stato == "Aperta"
    /** Il giorno (gg/mm/aaaa) è dentro la trasferta. */
    fun contiene(giorno: String): Boolean {
        fun g(d: String) = d.split('/').mapNotNull { it.toIntOrNull() }.let { if (it.size == 3) it[2] * 10000 + it[1] * 100 + it[0] else null }
        val x = g(giorno) ?: return false
        val da = g(dal) ?: return false
        return da <= x && x <= (g(al) ?: Int.MAX_VALUE)
    }

    /** Oggi è dentro la trasferta (dal… al, o in corso). */
    fun inCorsoOggi(): Boolean {
        fun g(d: String) = d.split('/').mapNotNull { it.toIntOrNull() }.let { if (it.size == 3) it[2] * 10000 + it[1] * 100 + it[0] else null }
        val c = java.util.Calendar.getInstance()
        val oggi = c.get(java.util.Calendar.YEAR) * 10000 + (c.get(java.util.Calendar.MONTH) + 1) * 100 + c.get(java.util.Calendar.DAY_OF_MONTH)
        val dal = g(dal) ?: return false
        return dal <= oggi && oggi <= (g(al) ?: Int.MAX_VALUE)
    }
}

fun leggiTrasferte(t: String): List<Trasferta> = t.lines().filter { it.isNotBlank() }.map {
    val f = it.split('\t') + List(11) { "" }
    Trasferta(f[0], f[1], f[2], f[3], f[4], f[5], f[6], f[7].toIntOrNull() ?: 0, f[8].toLongOrNull() ?: 0, f[9], f[10])
}

fun euro(cent: Long): String {
    val s = "%,.2f".format(java.util.Locale.ITALY, cent / 100.0)
    return "€ $s"
}

@Composable
fun App() {
    var stato by remember { mutableStateOf(Nucleo.esegui("stato").map { Nucleo.campi(it) }.getOrDefault(emptyMap())) }
    if (Avvio.bloccato.isNotEmpty()) {
        TelefonoBloccato(Avvio.bloccato) {
            Avvio.bloccato = ""
            stato = Nucleo.esegui("stato").map { Nucleo.campi(it) }.getOrDefault(emptyMap())
        }
    } else if (stato["attivato"] == "1") {
        Navigazione(nome = stato["nome"] ?: "")
    } else {
        Attivazione(serverIniziale = stato["server"] ?: "") {
            stato = Nucleo.esegui("stato").map { Nucleo.campi(it) }.getOrDefault(emptyMap())
        }
    }
}

/** L'ufficio ha bloccato il telefono: i dati sono già stati cancellati. */
@Composable
fun TelefonoBloccato(id: String, attivaDiNuovo: () -> Unit) {
    Column(Modifier.fillMaxSize().background(Color.White).systemBarsPadding().padding(start = 24.dp, end = 24.dp, top = 40.dp, bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Box(Modifier.size(72.dp).background(Color(0xFFF1ECF8), RoundedCornerShape(36.dp)), contentAlignment = Alignment.Center) {
            Icon(Icone.lucchetto, null, tint = Color(0xFF5E3F96), modifier = Modifier.size(38.dp))
        }
        Text("Telefono bloccato", fontSize = 28.sp, fontWeight = FontWeight.Bold, color = Tema.testo)
        Text("L'ufficio ha bloccato questo telefono (ID $id). I dati dell'app sono stati cancellati da questo telefono; quelli già inviati sono al sicuro sul server.", fontSize = 18.sp, color = GRIGIO_SCURO)
        Text("Se lo hai ritrovato o hai un telefono nuovo, rifai l'attivazione in ufficio con un QR nuovo.", fontSize = 18.sp, color = GRIGIO_SCURO)
        Spacer(Modifier.weight(1f))
        Button(onClick = attivaDiNuovo, modifier = Modifier.fillMaxWidth().height(64.dp), shape = RoundedCornerShape(16.dp)) {
            Text("Attiva di nuovo", fontSize = 20.sp, fontWeight = FontWeight.Medium)
        }
    }
}

/** Pila delle pagine: si vede l'ultima, «indietro» la toglie. */
@Composable
fun Navigazione(nome: String) {
    // si apre sulla trasferta di oggi (come nel prototipo), con l'elenco dietro
    val pila = remember {
        val oggi = Nucleo.esegui("trasferte").map { leggiTrasferte(it) }.getOrDefault(emptyList()).firstOrNull { it.modificabile && it.inCorsoOggi() }
        mutableStateListOf<Schermo>(Schermo.Trasferte).apply { if (oggi != null) add(Schermo.Trasferta(oggi.uuid)) }
    }
    val opzioni = remember { Opzioni.carica() }
    fun vai(s: Schermo) { pila.add(s) }
    MenuApp.vai = { d -> while (pila.size > 1) pila.removeAt(pila.size - 1); if (d != Schermo.Trasferte) pila.add(d) }
    // dalla notifica «Da assegnare»
    LaunchedEffect(Avvio.apriDaAssegnare) { if (Avvio.apriDaAssegnare) { Avvio.apriDaAssegnare = false; MenuApp.vai(Schermo.DaAssegnare) } }
    // la sincronizzazione all'apertura si fa anche se si parte dalla trasferta
    val contestoApp = LocalContext.current
    LaunchedEffect(Unit) { avvioUnaVolta(contestoApp) }
    fun indietro() { if (pila.size > 1) pila.removeAt(pila.size - 1) }
    BackHandler(enabled = pila.size > 1) { indietro() }
    when (val s = pila.last()) {
        Schermo.Trasferte -> Trasferte(nome, menu = { vai(it) }, modifica = { vai(Schermo.NuovaTrasferta(it)) }) { vai(Schermo.Trasferta(it)) }
        is Schermo.Trasferta -> SchermataTrasferta(s.uuid, ::vai, ::indietro)
        is Schermo.Elenco -> SchermataElenco(s.trasferta, ::vai, ::indietro)
        is Schermo.Spesa -> SchermataSpesa(s.editor, opzioni, ::vai, ::indietro)
        is Schermo.Foto -> SchermataFoto(s.editor, s.indice, ::indietro)
        is Schermo.Percorsi -> SchermataPercorsi(s.trasferta, s.modificabile, ::vai, ::indietro)
        is Schermo.Percorso -> SchermataPercorso(s.editor, ::vai, ::indietro)
        is Schermo.Mappa -> SchermataMappa(s.editor, s.campo, s.iniziale, ::indietro)
        is Schermo.Nota -> SchermataNota(s.trasferta, s.titolo, ::vai, ::indietro)
        is Schermo.Anteprima -> SchermataAnteprima(s.trasferta, s.titolo, s.file, ::vai, ::indietro)
        is Schermo.Invio -> SchermataInvio(s.trasferta, s.titolo, fatto = {
            // inviata: si torna alla trasferta (che ora è «inviata»)
            while (pila.size > 1 && pila.last() !is Schermo.Trasferta) pila.removeAt(pila.size - 1)
            val t = pila.last()
            if (t is Schermo.Trasferta) { pila.removeAt(pila.size - 1); pila.add(Schermo.Trasferta(t.uuid)) }
        }, impostazioni = { vai(Schermo.Impostazioni) }, indietro = ::indietro)
        Schermo.Rimborsi -> SchermataRimborsi(::indietro)
        Schermo.Commesse -> SchermataCommesse(::vai, ::indietro)
        is Schermo.Commessa -> SchermataCommessa(s.uuid, ::indietro)
        is Schermo.NuovaTrasferta -> SchermataNuovaTrasferta(s.uuid,
            fatto = { u -> indietro(); if (s.uuid.isEmpty()) vai(Schermo.Trasferta(u)) },
            cancellata = { while (pila.size > 1) pila.removeAt(pila.size - 1) },
            indietro = ::indietro)
        Schermo.Impostazioni -> SchermataImpostazioni(::indietro)
        Schermo.DaAssegnare -> SchermataDaAssegnare(::vai, ::indietro)
    }
}

@Composable
fun Barra(titolo: String, sotto: String) {
    Column(Modifier.fillMaxWidth().background(Tema.blu).padding(horizontal = 16.dp, vertical = 10.dp)) {
        Text(titolo, color = Color.White, fontSize = 22.sp, fontWeight = FontWeight.Medium)
        if (sotto.isNotEmpty()) Text(sotto, color = Color(0xFFD6E4F5), fontSize = 16.sp)
    }
}

@Composable
fun Attivazione(serverIniziale: String, attivato: () -> Unit) {
    var server by remember { mutableStateOf(serverIniziale.ifBlank { "http://" }) }
    var codice by remember { mutableStateOf("") }
    var utente by remember { mutableStateOf("") }
    var errore by remember { mutableStateOf("") }
    var occupato by remember { mutableStateOf(false) }
    var aMano by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val contesto = LocalContext.current
    fun attiva() {
        occupato = true
        errore = ""
        scope.launch {
            val nome = "${Build.MANUFACTURER} ${Build.MODEL}"
            val r = withContext(Dispatchers.IO) { Nucleo.esegui("attiva", "server" to server.trim(), "codice" to codice.trim(), "nome" to nome) }
            occupato = false
            r.onSuccess {
                // in ufficio: subito la chiave del collegamento sicuro
                withContext(Dispatchers.IO) { runCatching { Tunnel.registra() } }
                attivato()
            }.onFailure { errore = it.message ?: "attivazione non riuscita"; aMano = true }
        }
    }
    fun inquadra() {
        val opzioni = GmsBarcodeScannerOptions.Builder().setBarcodeFormats(Barcode.FORMAT_QR_CODE).build()
        GmsBarcodeScanning.getClient(contesto, opzioni).startScan()
            .addOnSuccessListener { b ->
                Nucleo.esegui("leggi_qr", "testo" to (b.rawValue ?: ""))
                    .onSuccess { t ->
                        val c = Nucleo.campi(t)
                        server = c["server"] ?: server
                        codice = c["codice"] ?: ""
                        utente = c["utente"] ?: ""
                        attiva()
                    }
                    .onFailure { errore = it.message ?: "QR non valido" }
            }
            .addOnFailureListener { errore = "Fotocamera non disponibile (${it.message}). Scrivi indirizzo e codice a mano."; aMano = true }
    }
    Column(Modifier.fillMaxSize().background(Color.White).systemBarsPadding().verticalScroll(rememberScrollState()).padding(start = 24.dp, end = 24.dp, top = 40.dp, bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp)) {
        Box(Modifier.size(64.dp).background(Tema.blu, RoundedCornerShape(18.dp)), contentAlignment = Alignment.Center) {
            Icon(Icone.ricevuta, null, tint = Color.White, modifier = Modifier.size(34.dp))
        }
        Text("Note Spese FIS", fontSize = 28.sp, fontWeight = FontWeight.Bold, color = Tema.testo)
        Text("Questo telefono non è ancora attivato.", fontSize = 19.sp, color = GRIGIO_SCURO)
        Column(Modifier.fillMaxWidth().background(Tema.sfondo, RoundedCornerShape(16.dp)).padding(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            listOf(
                "Collega il telefono alla stessa rete del server (Wi-Fi dell'ufficio, hotspot o cavo).",
                "Inquadra il QR che l'ufficio ti mostra sul PC (Utenti e dispositivi › Codice per attivare il telefono): l'app si collega da sola.",
            ).forEachIndexed { i, t ->
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Box(Modifier.size(32.dp).background(Tema.blu, RoundedCornerShape(16.dp)), contentAlignment = Alignment.Center) { Text("${i + 1}", color = Color.White, fontWeight = FontWeight.Bold) }
                    Text(t, fontSize = 17.sp, color = Tema.testo)
                }
            }
        }
        Button(onClick = { inquadra() }, enabled = !occupato, modifier = Modifier.fillMaxWidth().height(64.dp), shape = RoundedCornerShape(16.dp)) {
            Text(if (occupato) "Attivazione…" else "Inquadra il QR", fontSize = 19.sp, fontWeight = FontWeight.Medium)
        }
        if (utente.isNotEmpty()) Text("Utente: $utente · Server: ${server.trim()}", fontSize = 15.sp, color = Tema.grigio)
        if (errore.isNotEmpty()) Text(errore, color = Tema.avviso, fontSize = 15.sp)
        if (!aMano) {
            TextButton(onClick = { aMano = true }) { Text("Scrivi indirizzo e codice a mano", fontSize = 16.sp) }
        } else {
            OutlinedTextField(server, { server = it; errore = "" }, label = { Text("Server") }, singleLine = true, modifier = Modifier.fillMaxWidth(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri))
            OutlinedTextField(codice, { codice = it.uppercase(); errore = "" }, label = { Text("Codice (es. 4K7P-92QM)") }, singleLine = true, modifier = Modifier.fillMaxWidth(),
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Characters))
            OutlinedButton(
                onClick = { attiva() },
                enabled = !occupato && codice.count { it.isLetterOrDigit() } == 8,
                modifier = Modifier.fillMaxWidth().height(52.dp), shape = RoundedCornerShape(14.dp),
            ) { Text("Attiva", fontSize = 17.sp) }
        }
        Text("Nessuna password da scrivere. Il QR resta a schermo 30 secondi e vale una volta sola.", fontSize = 15.sp, color = Tema.grigio)
    }
}

/** All'apertura dell'app, una volta: sincronizza, cambi di oggi, versione nuova dell'app. */
suspend fun avvioUnaVolta(c: android.content.Context) {
    if (Avvio.sincronizzato) return
    Avvio.sincronizzato = true
    kotlinx.coroutines.coroutineScope {
        launch { Cambi.aggiornaOggi() }
        Avvio.sincronizzando = true
        val r = withContext(Dispatchers.IO) { Nucleo.esegui("sincronizza") }
        Avvio.sincronizzando = false
        Avvio.esitoSincro = Avvio.esito(r)
        if (r.isSuccess) withContext(Dispatchers.IO) {
            Aggiornamento.controlla(c)
            // collegamento sicuro: chiave pubblica al server, dati del tunnel (in ufficio)
            runCatching { Tunnel.registra() }
        }
    }
}

@Composable
fun Trasferte(nome: String, menu: (Schermo) -> Unit, modifica: (String) -> Unit, apri: (String) -> Unit) {
    var elenco by remember { mutableStateOf(listOf<Trasferta>()) }
    var daAssegnare by remember { mutableIntStateOf(0) }
    LaunchedEffect(Avvio.versioneDati) {
        elenco = Nucleo.esegui("trasferte").map { leggiTrasferte(it) }.getOrDefault(emptyList())
        daAssegnare = pagamentiDaAssegnare().size
    }
    // chiuse senza nota (es. solo foglio ore): non stanno più tra le aperte
    val aperte = elenco.filter { !it.inviata && !it.stato.startsWith("Chiusa") }
    val chiuse = elenco.filter { !it.inviata && it.stato.startsWith("Chiusa") }
    val inviate = elenco.filter { it.inviata }
    val oggi = aperte.firstOrNull { it.inCorsoOggi() }?.uuid
    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding()) {
        BarraApp("Trasferte", "$nome · FIS Impianti")
        LazyColumn(Modifier.weight(1f).padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp), contentPadding = PaddingValues(vertical = 16.dp)) {
            if (Aggiornamento.disponibile != null) item { AvvisoAggiornamento() }
            if (daAssegnare > 0) item { RiquadroDaAssegnare(daAssegnare) { menu(Schermo.DaAssegnare) } }
            if (elenco.isEmpty()) item { Text(if (Avvio.sincronizzando) "Sincronizzo…" else "Nessuna trasferta: creane una con «+ Nuova trasferta», o arrivano dal PC con la sincronizzazione.", color = Tema.grigio, fontSize = 16.sp) }
            listOf("APERTE" to aperte, "INVIATE" to inviate, "CHIUSE SENZA SPESE" to chiuse).forEach { (gruppo, lista) ->
                if (lista.isNotEmpty()) item(key = gruppo) { Text(gruppo, fontSize = 14.sp, fontWeight = FontWeight.Medium, color = Tema.grigio, modifier = Modifier.padding(top = 6.dp)) }
                items(lista, key = { it.uuid }) { t -> RigaTrasferta(t, t.uuid == oggi, { modifica(t.uuid) }) { apri(t.uuid) } }
            }
        }
        Column(Modifier.fillMaxWidth().background(Color.White).padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 20.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            // solo i problemi: la sincronizzazione riuscita non serve ripeterla qui
            if (Avvio.esitoSincro.startsWith("Non")) Text(Avvio.esitoSincro, fontSize = 14.sp, color = Tema.avviso)
            Button(onClick = { menu(Schermo.NuovaTrasferta("")) }, modifier = Modifier.fillMaxWidth().height(56.dp), shape = RoundedCornerShape(14.dp)) {
                Text("+ Nuova trasferta", fontSize = 17.sp, fontWeight = FontWeight.Medium)
            }
        }
    }
}

/** Una trasferta nell'elenco, come nel prototipo: matita a sinistra, riquadro bianco. */
@Composable
fun RigaTrasferta(t: Trasferta, diOggi: Boolean, modifica: () -> Unit, apri: () -> Unit) {
    Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (t.modificabile) OutlinedButton(onClick = modifica, modifier = Modifier.width(48.dp).fillMaxHeight(), contentPadding = PaddingValues(0.dp),
            shape = RoundedCornerShape(14.dp), border = BorderStroke(1.dp, Color(0xFFB9C0C8)), colors = ButtonDefaults.outlinedButtonColors(containerColor = Color.White),
        ) { Icon(Icone.matita, "Modifica la trasferta", tint = Tema.blu, modifier = Modifier.size(22.dp)) }
        Card(shape = RoundedCornerShape(16.dp), colors = CardDefaults.cardColors(containerColor = Color.White), elevation = CardDefaults.cardElevation(1.dp),
            border = if (diOggi) BorderStroke(2.dp, Tema.blu) else null, modifier = Modifier.weight(1f)) {
            Column(Modifier.clickable { apri() }.padding(horizontal = 16.dp, vertical = 14.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Top) {
                    Text("${t.commessa} - ${t.luogo.ifBlank { t.paese }} (${t.paese})", fontSize = 20.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                    Text(euro(t.totale), fontSize = 17.sp, fontWeight = FontWeight.Bold, maxLines = 1)
                }
                Text("${breve(t.dal)} – ${if (t.al.isEmpty()) "in corso" else breve(t.al)}", fontSize = 19.sp, fontWeight = FontWeight.Medium)
                if (t.cliente.isNotBlank()) Text(t.cliente, fontSize = 17.sp, color = GRIGIO_SCURO)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text("${t.nSpese} spese", fontSize = 13.sp, color = Tema.grigio)
                    when {
                        t.inviata -> Text("nota spese inviata" + if (t.statoServer != "Inviata") " · ${t.statoServer.lowercase()}" else "", fontSize = 13.sp, fontWeight = FontWeight.Medium,
                            color = Color(0xFF1B3F66), modifier = Modifier.background(Color(0xFFE7F1FB), RoundedCornerShape(8.dp)).padding(horizontal = 10.dp, vertical = 2.dp))
                        t.statoServer == "Respinta" -> Text("nota spese respinta", fontSize = 13.sp, fontWeight = FontWeight.Medium,
                            color = Color(0xFF8A3F00), modifier = Modifier.background(Color(0xFFFFF1E0), RoundedCornerShape(8.dp)).padding(horizontal = 10.dp, vertical = 2.dp))
                    }
                }
            }
        }
    }
}
