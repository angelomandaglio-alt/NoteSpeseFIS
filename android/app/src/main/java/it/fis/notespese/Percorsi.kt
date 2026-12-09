package it.fis.notespese

import android.Manifest
import android.app.DatePickerDialog
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch

/** Il percorso in modifica: campi come testo, più la posizione GPS di partenza. */
class EditorPercorso(campi: Map<String, String>) {
    var campi by mutableStateOf(campi)
    var errore by mutableStateOf("")
    /** Punti trovati sulla mappa (indirizzo scelto, «Parto da qui», punto sulla mappa): i km si calcolano da qui. */
    var puntoDa by mutableStateOf<Punto?>(null)
    var puntoA by mutableStateOf<Punto?>(null)
    fun punto(campo: String) = if (campo == "arrivo") puntoA else puntoDa
    fun scegli(campo: String, testo: String, p: Punto) {
        if (campo == "arrivo") puntoA = p else puntoDa = p
        metti(campo, testo)
    }
    val nuovo get() = campi["uuid"].isNullOrEmpty()
    val modificabile get() = campi["modificabile"] == "1"
    fun metti(k: String, v: String) { campi = campi + (k to v); errore = "" }
}

// ----------------------------------------------------------------------
// Elenco dei percorsi della trasferta
// ----------------------------------------------------------------------

@Composable
fun SchermataPercorsi(trasferta: String, modificabile: Boolean, vai: (Schermo) -> Unit, indietro: () -> Unit) {
    var auto by remember { mutableStateOf(emptyMap<String, String>()) }
    var righe by remember { mutableStateOf(emptyList<Map<String, String>>()) }
    var errore by remember { mutableStateOf("") }
    LaunchedEffect(trasferta) {
        val r = Nucleo.esegui("percorsi", "trasferta" to trasferta).getOrDefault("").lines().filter { it.isNotBlank() }.map { Nucleo.campi(it) }
        auto = r.firstOrNull() ?: emptyMap()
        righe = r.drop(1)
    }
    fun nuovo() {
        Nucleo.esegui("nuovo_percorso", "trasferta" to trasferta)
            .onSuccess { vai(Schermo.Percorso(EditorPercorso(Nucleo.campi(it)))) }
            .onFailure { errore = it.message ?: "" }
    }
    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding()) {
        BarraIndietro("Percorsi in auto", "${righe.size} percorsi", indietro)
        LazyColumn(Modifier.weight(1f).padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp), contentPadding = PaddingValues(vertical = 12.dp)) {
            item {
                Card(shape = RoundedCornerShape(14.dp), colors = CardDefaults.cardColors(containerColor = Color(0xFFE7F1FB)), modifier = Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        if (auto["auto"].isNullOrEmpty()) Text(auto["nota_auto"].orEmpty(), fontSize = 15.sp, color = Tema.avviso)
                        else {
                            Text("Auto: ${auto["nome_auto"].orEmpty()}", fontSize = 16.sp, fontWeight = FontWeight.Medium)
                            if (auto["tariffa"].orEmpty().isNotEmpty()) Text("Tariffa ACI ${auto["tariffa"]} €/km", fontSize = 15.sp)
                            if (auto["nota_auto"].orEmpty().isNotEmpty()) Text(auto["nota_auto"].orEmpty(), fontSize = 13.sp, color = Tema.grigio)
                        }
                    }
                }
            }
            if (errore.isNotEmpty()) item { Text(errore, color = Tema.avviso) }
            if (righe.isEmpty()) item { Text("Nessun percorso in auto.", fontSize = 16.sp, color = Tema.grigio) }
            items(righe, key = { it["uuid"].orEmpty() }) { r ->
                Card(shape = RoundedCornerShape(14.dp), colors = CardDefaults.cardColors(containerColor = Color.White), modifier = Modifier.fillMaxWidth()) {
                    Row(
                        Modifier.fillMaxWidth().clickable {
                            Nucleo.esegui("percorso", "uuid" to r["uuid"].orEmpty(), "trasferta" to trasferta)
                                .onSuccess { vai(Schermo.Percorso(EditorPercorso(Nucleo.campi(it)))) }
                                .onFailure { errore = it.message ?: "" }
                        }.padding(14.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(r["tragitto"].orEmpty(), fontSize = 17.sp, fontWeight = FontWeight.Medium)
                            Text("${r["data"].orEmpty()} · ${r["dettaglio"].orEmpty()}", fontSize = 14.sp, color = Tema.grigio)
                        }
                        Text(r["euro"].orEmpty(), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Tema.blu)
                    }
                }
            }
            item { Text("I rimborsi chilometrici sono anticipati da te: si sommano al «da rimborsare».", fontSize = 14.sp, color = Tema.grigio) }
        }
        if (modificabile) {
            Column(Modifier.fillMaxWidth().background(Color.White).padding(16.dp)) {
                Button(onClick = { nuovo() }, modifier = Modifier.fillMaxWidth().height(52.dp), shape = RoundedCornerShape(14.dp)) { Text("+ Nuovo percorso", fontSize = 17.sp) }
            }
        }
    }
}

// ----------------------------------------------------------------------
// Scheda del percorso
// ----------------------------------------------------------------------

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SchermataPercorso(e: EditorPercorso, vai: (Schermo) -> Unit, indietro: () -> Unit) {
    val contesto = LocalContext.current
    val scope = rememberCoroutineScope()
    val c = e.campi
    val ro = !e.modificabile
    var occupato by remember { mutableStateOf("") }
    var importo by remember { mutableStateOf(emptyMap<String, String>()) }
    var chiediElimina by remember { mutableStateOf(false) }
    val auto = remember { Nucleo.esegui("auto").getOrDefault("").lines().filter { it.isNotBlank() }.map { Nucleo.campi(it) }.map { it["valore"].orEmpty() to it["nome"].orEmpty() } }
    LaunchedEffect(c["km"], c["ar"], c["auto"], c["data"]) {
        importo = Nucleo.esegui("importo_percorso", *c.toList().toTypedArray()).map { Nucleo.campi(it) }.getOrDefault(emptyMap())
    }

    fun calcola() {
        occupato = "Calcolo i km sulla mappa…"
        scope.launch {
            runCatching {
                val da = e.puntoDa ?: Mappa.trova(e.campi["partenza"].orEmpty())
                val a = e.puntoA ?: Mappa.trova(e.campi["arrivo"].orEmpty())
                Mappa.km(da, a)
            }.onSuccess { km ->
                e.campi = e.campi + ("suggeriti" to km.toString()) + ("km" to km.toString())
            }.onFailure { e.errore = "Km non calcolati (${it.message}): scrivili a mano." }
            occupato = ""
        }
    }

    fun partoDaQui() {
        occupato = "Cerco dove sei…"
        scope.launch {
            runCatching {
                val p = Mappa.qui(contesto)
                e.scegli("partenza", Mappa.luogo(contesto, p).completo, p)
            }.onFailure { e.errore = it.message ?: "posizione non disponibile" }
            occupato = ""
        }
    }
    val permesso = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { r ->
        if (r.values.any { it }) partoDaQui() else e.errore = "Senza il permesso di posizione scrivi la partenza a mano."
    }

    if (chiediElimina) {
        AlertDialog(
            onDismissRequest = { chiediElimina = false },
            title = { Text("Cancellare il percorso?") },
            text = { Text("${c["partenza"].orEmpty()} → ${c["arrivo"].orEmpty()} del ${c["data"].orEmpty()}") },
            confirmButton = {
                TextButton(onClick = {
                    chiediElimina = false
                    Nucleo.esegui("elimina_percorso", "uuid" to c["uuid"].orEmpty(), "trasferta" to c["trasferta"].orEmpty())
                        .onSuccess { indietro() }.onFailure { e.errore = it.message ?: "" }
                }) { Text("Cancella") }
            },
            dismissButton = { TextButton(onClick = { chiediElimina = false }) { Text("Annulla") } },
        )
    }

    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding().imePadding()) {
        BarraIndietro(if (e.nuovo) "Nuovo percorso" else "Percorso", "", indietro)
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            // data
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text("Data", fontSize = 15.sp, fontWeight = FontWeight.Medium)
                OutlinedButton(
                    onClick = {
                        if (ro) return@OutlinedButton
                        val p = c["data"].orEmpty().split('/').mapNotNull { it.toIntOrNull() }
                        val oggi = java.util.Calendar.getInstance()
                        val (g, m, a) = if (p.size == 3) Triple(p[0], p[1] - 1, p[2])
                            else Triple(oggi.get(java.util.Calendar.DAY_OF_MONTH), oggi.get(java.util.Calendar.MONTH), oggi.get(java.util.Calendar.YEAR))
                        DatePickerDialog(contesto, { _, aa, mm, gg -> e.metti("data", "%02d/%02d/%04d".format(gg, mm + 1, aa)) }, a, m, g)
                            .apply { datePicker.maxDate = System.currentTimeMillis() }.show()
                    },
                    modifier = Modifier.fillMaxWidth().height(56.dp), shape = RoundedCornerShape(6.dp),
                ) { Text(c["data"].orEmpty(), fontSize = 17.sp, color = Tema.testo, modifier = Modifier.fillMaxWidth()) }
            }
            // partenza e arrivo: indirizzi proposti, «Parto da qui», punto sulla mappa
            CampoLuogo(e, "partenza", "Partenza", "es. Hotel Moxy, Chester", ro, vai)
            if (!ro) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = {
                    permesso.launch(arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION))
                }, enabled = occupato.isEmpty()) { Text("Parto da qui", fontSize = 15.sp) }
                OutlinedButton(onClick = { vai(Schermo.Mappa(e, "partenza")) }) { Text("Punto sulla mappa", fontSize = 15.sp) }
            }
            CampoLuogo(e, "arrivo", "Arrivo", "es. Shottonmill, cantiere", ro, vai)
            if (!ro) OutlinedButton(onClick = { vai(Schermo.Mappa(e, "arrivo")) }) { Text("Punto sulla mappa", fontSize = 15.sp) }
            // km con «Calcola km»
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text("Km (solo andata)", fontSize = 15.sp, fontWeight = FontWeight.Medium)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(c["km"].orEmpty(), { v -> e.metti("km", v.filter { it.isDigit() }) }, readOnly = ro, singleLine = true,
                        placeholder = { Text("0") }, keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        modifier = Modifier.weight(1f), textStyle = LocalTextStyle.current.copy(fontSize = 17.sp))
                    if (!ro) OutlinedButton(onClick = { calcola() }, enabled = occupato.isEmpty() && c["arrivo"].orEmpty().isNotBlank() && (c["partenza"].orEmpty().isNotBlank() || e.puntoDa != null),
                        contentPadding = PaddingValues(horizontal = 10.dp)) { Text("Calcola km", fontSize = 14.sp) }
                }
                if (c["suggeriti"].orEmpty().isNotEmpty()) Text("Suggerimento della mappa: ${c["suggeriti"]} km. È solo una proposta: puoi cambiarlo.", fontSize = 13.sp, color = Tema.grigio)
            }
            if (occupato.isNotEmpty()) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                CircularProgressIndicator(Modifier.size(22.dp)); Text(occupato, fontSize = 15.sp)
            }
            Row(Modifier.fillMaxWidth().clickable(enabled = !ro) { e.metti("ar", if (c["ar"] == "1") "0" else "1") }.padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Andata e ritorno", fontSize = 17.sp, modifier = Modifier.weight(1f))
                Switch(checked = c["ar"] == "1", onCheckedChange = { if (!ro) e.metti("ar", if (it) "1" else "0") })
            }
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text("Motivo", fontSize = 15.sp, fontWeight = FontWeight.Medium)
                OutlinedTextField(c["motivo"].orEmpty(), { e.metti("motivo", it) }, readOnly = ro, singleLine = true,
                    placeholder = { Text("es. dall'hotel al cantiere") }, modifier = Modifier.fillMaxWidth(), textStyle = LocalTextStyle.current.copy(fontSize = 17.sp))
            }
            // auto: si sceglie solo se ce n'è più d'una
            if (auto.size > 1 && !ro) {
                var aperto by remember { mutableStateOf(false) }
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text("Auto", fontSize = 15.sp, fontWeight = FontWeight.Medium)
                    ExposedDropdownMenuBox(expanded = aperto, onExpandedChange = { aperto = it }) {
                        OutlinedTextField(auto.firstOrNull { it.first == c["auto"] }?.second.orEmpty(), {}, readOnly = true, singleLine = true,
                            trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(expanded = aperto) },
                            modifier = Modifier.fillMaxWidth().menuAnchor(MenuAnchorType.PrimaryNotEditable), textStyle = LocalTextStyle.current.copy(fontSize = 17.sp))
                        ExposedDropdownMenu(expanded = aperto, onDismissRequest = { aperto = false }) {
                            auto.forEach { (v, n) -> DropdownMenuItem(text = { Text(n, fontSize = 17.sp) }, onClick = { aperto = false; e.metti("auto", v) }) }
                        }
                    }
                }
            }
            // riquadro dell'importo
            Card(shape = RoundedCornerShape(14.dp), colors = CardDefaults.cardColors(containerColor = Color(0xFFE7F1FB)), modifier = Modifier.fillMaxWidth()) {
                Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(auto.firstOrNull { it.first == c["auto"] }?.second ?: "Nessuna auto", fontSize = 15.sp, fontWeight = FontWeight.Medium)
                    if (importo["tariffa"].orEmpty().isNotEmpty()) Text("${importo["km_totali"].orEmpty()} km × ${importo["tariffa"]} €/km", fontSize = 15.sp)
                    Text(importo["euro"].orEmpty(), fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Tema.blu)
                    if (c["nota_auto"].orEmpty().isNotEmpty()) Text(c["nota_auto"].orEmpty(), fontSize = 13.sp, color = Tema.grigio)
                    Text("L'auto e la tariffa ACI arrivano dal PC: si cambiano lì.", fontSize = 13.sp, color = Tema.grigio)
                }
            }
        }
        Column(Modifier.fillMaxWidth().background(Color.White).padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (e.errore.isNotEmpty()) Text(e.errore, color = Tema.avviso, fontSize = 15.sp)
            if (e.modificabile) Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                if (!e.nuovo) OutlinedButton(onClick = { chiediElimina = true }, modifier = Modifier.weight(1f).height(52.dp), shape = RoundedCornerShape(14.dp)) {
                    Text("Elimina", fontSize = 16.sp, color = Tema.avviso)
                }
                Button(
                    onClick = {
                        Nucleo.esegui("salva_percorso", *e.campi.toList().toTypedArray()).onSuccess { indietro() }.onFailure { e.errore = it.message ?: "" }
                    },
                    modifier = Modifier.weight(2f).height(52.dp), shape = RoundedCornerShape(14.dp),
                ) { Text("Salva il percorso", fontSize = 17.sp) }
            }
        }
    }
}


/** Partenza o arrivo: mentre scrivi, propone gli indirizzi trovati sulla mappa. */
@Composable
private fun CampoLuogo(e: EditorPercorso, campo: String, etichetta: String, esempio: String, ro: Boolean, vai: (Schermo) -> Unit) {
    val contesto = LocalContext.current
    val testo = e.campi[campo].orEmpty()
    val trovato = e.punto(campo) != null
    val ricerca = ricercaLuoghi(if (ro || trovato) "" else testo)
    var proposte by remember { mutableStateOf(emptyList<Indirizzo>()) }
    LaunchedEffect(ricerca.risultati) { proposte = ricerca.risultati }
    val verde = Color(0xFF1E5E2E)
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(etichetta, fontSize = 15.sp, fontWeight = FontWeight.Medium)
        OutlinedTextField(
            testo, { v -> e.metti(campo, v); if (campo == "arrivo") e.puntoA = null else e.puntoDa = null },
            readOnly = ro, singleLine = true, placeholder = { Text(esempio) }, modifier = Modifier.fillMaxWidth(),
            textStyle = LocalTextStyle.current.copy(fontSize = 17.sp),
            colors = if (trovato) OutlinedTextFieldDefaults.colors(focusedBorderColor = verde, unfocusedBorderColor = verde) else OutlinedTextFieldDefaults.colors(),
        )
        if (trovato) Text("Trovato sulla mappa", fontSize = 13.sp, color = verde, fontWeight = FontWeight.Bold)
        if (!trovato && ricerca.cerca) Text(if (ricerca.risultati.isEmpty()) "Cerco i luoghi…" else "Cerco anche i nomi dei luoghi… intanto puoi già scegliere", fontSize = 13.sp, color = Tema.grigio)
        if (!trovato && ricerca.finita && ricerca.risultati.isEmpty() && testo.trim().length >= 3)
            Text("Nessun luogo trovato: scrivi meglio il nome, o scegli il punto sulla mappa.", fontSize = 13.sp, color = Tema.grigio)
        if (proposte.isNotEmpty()) {
            Card(shape = RoundedCornerShape(10.dp), colors = CardDefaults.cardColors(containerColor = Color.White), elevation = CardDefaults.cardElevation(3.dp), modifier = Modifier.fillMaxWidth()) {
                Text("Indirizzi trovati sulla mappa: tocca quello giusto", fontSize = 12.sp, color = Tema.grigio,
                    modifier = Modifier.fillMaxWidth().background(Color(0xFFF4F6F8)).padding(horizontal = 12.dp, vertical = 6.dp))
                proposte.forEach { p ->
                    HorizontalDivider(color = Color(0xFFE3E7EC))
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f).clickable { e.scegli(campo, p.completo, p.punto); proposte = emptyList() }.padding(start = 12.dp, top = 10.dp, bottom = 10.dp, end = 4.dp)) {
                            Text(p.nome, fontSize = 16.sp, fontWeight = FontWeight.Medium)
                            val sotto = listOf(p.tipo, p.dove).filter { it.isNotBlank() }.joinToString(" · ")
                            if (sotto.isNotBlank()) Text(sotto, fontSize = 13.sp, color = Tema.grigio)
                        }
                        // vedere il luogo sulla mappa prima di sceglierlo
                        TextButton(onClick = { proposte = emptyList(); vai(Schermo.Mappa(e, campo, p)) }) { Text("Mappa", fontSize = 14.sp) }
                    }
                }
            }
        }
    }
}


/** Stato della ricerca dei luoghi mentre si scrive. */
data class RicercaLuoghi(val risultati: List<Indirizzo> = emptyList(), val cerca: Boolean = false, val finita: Boolean = false)

/**
 * Cerca i luoghi del testo (dopo che hai smesso di scrivere): i risultati del
 * telefono compaiono subito, quelli di OpenStreetMap (con i nomi) appena arrivano.
 */
@Composable
fun ricercaLuoghi(testo: String): RicercaLuoghi {
    val contesto = LocalContext.current
    var stato by remember { mutableStateOf(RicercaLuoghi()) }
    LaunchedEffect(testo) {
        stato = RicercaLuoghi()
        if (testo.trim().length < 3) return@LaunchedEffect
        kotlinx.coroutines.delay(500) // aspetta che smetti di scrivere
        stato = RicercaLuoghi(cerca = true)
        kotlinx.coroutines.coroutineScope {
            var google = emptyList<Indirizzo>()
            var osm = emptyList<Indirizzo>()
            val g = launch { google = Mappa.cercaGoogle(contesto, testo); stato = stato.copy(risultati = Mappa.unisci(osm, google)) }
            val o = launch { osm = Mappa.cercaOsm(contesto, testo); stato = stato.copy(risultati = Mappa.unisci(osm, google)) }
            g.join(); o.join()
        }
        stato = stato.copy(cerca = false, finita = true)
    }
    return stato
}
