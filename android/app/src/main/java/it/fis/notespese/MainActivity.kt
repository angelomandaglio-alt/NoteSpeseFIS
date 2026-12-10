package it.fis.notespese

import androidx.activity.enableEdgeToEdge

import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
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
    override fun onCreate(savedInstanceState: Bundle?) {
        // barra in alto (ora, batteria) trasparente con le icone scure: si leggono sullo sfondo chiaro
        enableEdgeToEdge(
            statusBarStyle = androidx.activity.SystemBarStyle.light(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT),
            navigationBarStyle = androidx.activity.SystemBarStyle.light(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        ReteLocale.inizia(this)
        // ANDROID_ID: fisso per questo telefono (anche dopo cancellazione dei dati):
        // riattivandolo resta un dispositivo solo sul server. Il MAC Android non lo dà più.
        @android.annotation.SuppressLint("HardwareIds")
        val apparecchio = android.provider.Settings.Secure.getString(contentResolver, android.provider.Settings.Secure.ANDROID_ID).orEmpty()
        Nucleo.esegui("apri", "cartella" to filesDir.resolve("dati").absolutePath, "apparecchio" to apparecchio)
        setContent {
            MaterialTheme(colorScheme = lightColorScheme(primary = Tema.blu, background = Tema.sfondo)) {
                App()
            }
        }
    }
}

/** Cose da fare una volta per apertura dell'app. */
object Avvio {
    var sincronizzato = false
    /** ID del telefono se l'ufficio lo ha bloccato (dati già cancellati). */
    var bloccato by mutableStateOf("")
    /** Esito di una sincronizzazione: se è «bloccato» lo segna. */
    fun esito(r: Result<String>): String = r.fold({ "Sincronizzato: $it" }, {
        val m = it.message.orEmpty()
        if (m.startsWith("bloccato:")) { bloccato = m.removePrefix("bloccato:"); "" } else "Non sincronizzato: $m"
    })
}

/** Una trasferta come arriva dalla libreria comune. */
data class Trasferta(
    val uuid: String, val commessa: String, val luogo: String, val paese: String,
    val dal: String, val al: String, val stato: String, val nSpese: Int,
    val totale: Long, val statoServer: String,
)

fun leggiTrasferte(t: String): List<Trasferta> = t.lines().filter { it.isNotBlank() }.map {
    val f = it.split('\t') + List(10) { "" }
    Trasferta(f[0], f[1], f[2], f[3], f[4], f[5], f[6], f[7].toIntOrNull() ?: 0, f[8].toLongOrNull() ?: 0, f[9])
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
    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding().padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically)) {
        Text("Telefono bloccato", fontSize = 26.sp, fontWeight = FontWeight.Bold, color = Tema.testo)
        Text("L'ufficio ha bloccato questo telefono (ID $id).", fontSize = 17.sp, color = Tema.testo)
        Text("I dati dell'app sono stati cancellati da questo telefono; quelli già inviati sono al sicuro sul server.", fontSize = 17.sp, color = Tema.testo)
        Text("Se lo hai ritrovato o hai un telefono nuovo, rifai l'attivazione in ufficio con un QR nuovo.", fontSize = 17.sp, color = Tema.grigio)
        Button(onClick = attivaDiNuovo, modifier = Modifier.fillMaxWidth().height(56.dp), shape = RoundedCornerShape(14.dp)) {
            Text("Attiva di nuovo", fontSize = 17.sp)
        }
    }
}

/** Pila delle pagine: si vede l'ultima, «indietro» la toglie. */
@Composable
fun Navigazione(nome: String) {
    val pila = remember { mutableStateListOf<Schermo>(Schermo.Trasferte) }
    val opzioni = remember { Opzioni.carica() }
    fun vai(s: Schermo) { pila.add(s) }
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
            r.onSuccess { attivato() }.onFailure { errore = it.message ?: "attivazione non riuscita"; aMano = true }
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
    Column(Modifier.fillMaxSize().background(Color.White).systemBarsPadding().padding(24.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Text("Note Spese FIS", fontSize = 28.sp, fontWeight = FontWeight.Bold, color = Tema.blu)
        Text("Attiva questo telefono: inquadra il QR che l'amministratore apre sul server (Utenti e dispositivi › «Codice per attivare il telefono»).", fontSize = 17.sp, color = Tema.testo)
        Button(onClick = { inquadra() }, enabled = !occupato, modifier = Modifier.fillMaxWidth().height(60.dp), shape = RoundedCornerShape(14.dp)) {
            Text(if (occupato) "Attivazione…" else "Inquadra il QR", fontSize = 18.sp, fontWeight = FontWeight.Medium)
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
        Text("Il telefono deve raggiungere il server: stessa rete (o VPN). Prova: apri l'indirizzo del server nel browser del telefono, deve comparire la pagina di Note Spese. Il codice vale 10 minuti e una volta sola.", fontSize = 14.sp, color = Tema.grigio)
    }
}

@Composable
fun Trasferte(nome: String, menu: (Schermo) -> Unit, modifica: (String) -> Unit, apri: (String) -> Unit) {
    var elenco by remember { mutableStateOf(listOf<Trasferta>()) }
    var esito by remember { mutableStateOf("") }
    var occupato by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val contesto = androidx.compose.ui.platform.LocalContext.current
    fun ricarica() { elenco = Nucleo.esegui("trasferte").map { leggiTrasferte(it) }.getOrDefault(emptyList()) }
    fun sincronizza() {
        occupato = true
        scope.launch {
            val r = withContext(Dispatchers.IO) { Nucleo.esegui("sincronizza") }
            occupato = false
            esito = Avvio.esito(r)
            ricarica()
            // versione nuova dell'app sul server?
            if (r.isSuccess) withContext(Dispatchers.IO) { Aggiornamento.controlla(contesto) }
        }
    }
    LaunchedEffect(Unit) {
        ricarica()
        // una volta sola all'apertura dell'app, non a ogni ritorno sull'elenco
        if (!Avvio.sincronizzato) {
            Avvio.sincronizzato = true
            sincronizza()
            // cambi ufficiali di oggi (BCE, banche centrali), come il PC all'avvio
            scope.launch { Cambi.aggiornaOggi() }
        }
    }
    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding()) {
        Box {
            Barra("Trasferte", "$nome · FIS Impianti")
            var aperto by remember { mutableStateOf(false) }
            Box(Modifier.align(Alignment.CenterEnd).padding(end = 4.dp)) {
                IconButton(onClick = { aperto = true }) { Icon(androidx.compose.material.icons.Icons.Filled.Menu, "Menu", tint = Color.White) }
                DropdownMenu(expanded = aperto, onDismissRequest = { aperto = false }) {
                    DropdownMenuItem(text = { Text("Commesse", fontSize = 18.sp) }, onClick = { aperto = false; menu(Schermo.Commesse) })
                    DropdownMenuItem(text = { Text("Rimborsi", fontSize = 18.sp) }, onClick = { aperto = false; menu(Schermo.Rimborsi) })
                    DropdownMenuItem(text = { Text("Impostazioni", fontSize = 18.sp) }, onClick = { aperto = false; menu(Schermo.Impostazioni) })
                }
            }
        }
        LazyColumn(Modifier.weight(1f).padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp), contentPadding = PaddingValues(vertical = 16.dp)) {
            if (Aggiornamento.disponibile != null) item { AvvisoAggiornamento() }
            if (elenco.isEmpty()) item { Text("Nessuna trasferta: creane una con «+ Nuova trasferta», o arrivano dal PC con la sincronizzazione.", color = Tema.grigio, fontSize = 16.sp) }
            items(elenco, key = { it.uuid }) { t ->
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                // matita a sinistra: modifica la trasferta (date, paese, commessa)
                OutlinedButton(onClick = { modifica(t.uuid) }, modifier = Modifier.width(52.dp).height(52.dp), contentPadding = PaddingValues(0.dp),
                    shape = RoundedCornerShape(14.dp)) { Icon(androidx.compose.material.icons.Icons.Filled.Edit, "Modifica la trasferta", tint = Tema.blu) }
                Card(shape = RoundedCornerShape(16.dp), colors = CardDefaults.cardColors(containerColor = Color.White), modifier = Modifier.weight(1f)) {
                    Column(Modifier.clickable { apri(t.uuid) }.padding(14.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                            Text("${t.commessa} - ${t.luogo.ifBlank { t.paese }} (${t.paese})", fontSize = 20.sp, fontWeight = FontWeight.Bold)
                            Text(euro(t.totale), fontSize = 17.sp, fontWeight = FontWeight.Bold)
                        }
                        Text(if (t.al.isNotEmpty()) "${t.dal} – ${t.al}" else "dal ${t.dal}", fontSize = 18.sp)
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text("${t.nSpese} spese", fontSize = 14.sp, color = Tema.grigio)
                            if (t.statoServer.isNotEmpty()) Text(t.statoServer, fontSize = 14.sp, fontWeight = FontWeight.Medium,
                                color = if (t.statoServer == "Respinta") Tema.avviso else Tema.blu)
                        }
                    }
                }
                }
            }
        }
        Column(Modifier.fillMaxWidth().background(Color.White).padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (esito.isNotEmpty()) Text(esito, fontSize = 14.sp, color = Tema.grigio)
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedButton(onClick = { sincronizza() }, enabled = !occupato, modifier = Modifier.weight(1f).height(52.dp), shape = RoundedCornerShape(14.dp)) {
                    Text(if (occupato) "Sincronizzo…" else "Sincronizza", fontSize = 16.sp)
                }
                Button(onClick = { menu(Schermo.NuovaTrasferta("")) }, modifier = Modifier.weight(1f).height(52.dp), shape = RoundedCornerShape(14.dp)) {
                    Text("+ Nuova trasferta", fontSize = 16.sp)
                }
            }
        }
    }
}
