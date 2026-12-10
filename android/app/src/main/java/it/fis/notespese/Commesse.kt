package it.fis.notespese

import android.app.DatePickerDialog
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private val VERDE_C = Color(0xFF1E5E2E)
private const val NUOVA = "+"

private fun righe(comando: String, vararg a: Pair<String, String>) =
    Nucleo.esegui(comando, *a).getOrDefault("").lines().filter { it.isNotBlank() }.map { Nucleo.campi(it) }

@Composable
private fun Etichetta(t: String) = Text(t, fontSize = 15.sp, fontWeight = FontWeight.Medium, color = Tema.testo)

/** Tendina semplice: (valore, nome). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Tendina(scelte: List<Pair<String, String>>, valore: String, abilitata: Boolean = true, cambia: (String) -> Unit) {
    var aperto by remember { mutableStateOf(false) }
    ExposedDropdownMenuBox(expanded = aperto, onExpandedChange = { if (abilitata) aperto = it }) {
        OutlinedTextField(
            scelte.firstOrNull { it.first == valore }?.second ?: "scegli", {}, readOnly = true, singleLine = true, enabled = abilitata,
            trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(expanded = aperto) },
            modifier = Modifier.fillMaxWidth().menuAnchor(MenuAnchorType.PrimaryNotEditable), textStyle = LocalTextStyle.current.copy(fontSize = 16.sp),
        )
        ExposedDropdownMenu(expanded = aperto, onDismissRequest = { aperto = false }) {
            scelte.forEach { (v, n) -> DropdownMenuItem(text = { Text(n, fontSize = 16.sp) }, onClick = { aperto = false; cambia(v) }) }
        }
    }
}

@Composable
private fun CampoGiorno(testo: String, vuoto: String, abilitato: Boolean, cambia: (String) -> Unit) {
    val contesto = LocalContext.current
    OutlinedButton(
        onClick = {
            val p = testo.split('/').mapNotNull { it.toIntOrNull() }
            val oggi = java.util.Calendar.getInstance()
            val (g, m, a) = if (p.size == 3) Triple(p[0], p[1] - 1, p[2])
                else Triple(oggi.get(java.util.Calendar.DAY_OF_MONTH), oggi.get(java.util.Calendar.MONTH), oggi.get(java.util.Calendar.YEAR))
            DatePickerDialog(contesto, { _, aa, mm, gg -> cambia("%02d/%02d/%04d".format(gg, mm + 1, aa)) }, a, m, g).show()
        },
        enabled = abilitato, modifier = Modifier.fillMaxWidth().height(52.dp), shape = RoundedCornerShape(8.dp),
    ) { Text(testo.ifBlank { vuoto }, fontSize = 16.sp, color = Tema.testo, modifier = Modifier.fillMaxWidth()) }
}

// ----------------------------------------------------------------------
// Nuova trasferta (o modifica)
// ----------------------------------------------------------------------

/** Trasferta nuova (uuid vuoto) o da modificare; `fatto` riceve l'UUID salvato. */
@Composable
fun SchermataNuovaTrasferta(uuid: String, fatto: (String) -> Unit, cancellata: () -> Unit, indietro: () -> Unit) {
    var c by remember { mutableStateOf(emptyMap<String, String>()) }
    var commesse by remember { mutableStateOf(emptyList<Pair<String, String>>()) }
    var paesi by remember { mutableStateOf(emptyList<Pair<String, String>>()) }
    var simile by remember { mutableStateOf(emptyMap<String, String>()) }
    var errore by remember { mutableStateOf("") }
    var chiediCancella by remember { mutableStateOf(false) }
    LaunchedEffect(uuid) {
        commesse = righe("commesse_scelta").map { it["valore"].orEmpty() to it["nome"].orEmpty() } + (NUOVA to "Non c'è: nuova commessa provvisoria…")
        paesi = righe("paesi").map { it["valore"].orEmpty() to it["nome"].orEmpty() }
        c = Nucleo.esegui(if (uuid.isEmpty()) "nuova_trasferta" else "trasferta_campi", "uuid" to uuid).map { Nucleo.campi(it) }.getOrDefault(emptyMap())
        if (c["commessa"].isNullOrEmpty()) c = c + ("commessa" to NUOVA)
    }
    fun metti(k: String, v: String) { c = c + (k to v); errore = "" }
    // numero della commessa nuova: «C'è già: … Usa questa»
    LaunchedEffect(c["c_numero"]) {
        simile = if ((c["c_numero"] ?: "").isBlank()) emptyMap() else Nucleo.esegui("commessa_simile", "numero" to c["c_numero"].orEmpty()).map { Nucleo.campi(it) }.getOrDefault(emptyMap())
    }
    val ro = c["modificabile"] == "0"
    val nuovaComm = c["commessa"] == NUOVA

    if (chiediCancella) {
        AlertDialog(
            onDismissRequest = { chiediCancella = false },
            title = { Text("Cancellare la trasferta?") },
            text = { Text("Con tutte le sue spese, foto e percorsi (${c["spese"] ?: "0"}).") },
            confirmButton = { TextButton(onClick = { chiediCancella = false; Nucleo.esegui("elimina_trasferta", "uuid" to uuid).onSuccess { cancellata() }.onFailure { errore = it.message ?: "" } }) { Text("Cancella") } },
            dismissButton = { TextButton(onClick = { chiediCancella = false }) { Text("Annulla") } },
        )
    }

    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding().imePadding()) {
        BarraIndietro(if (uuid.isEmpty()) "Nuova trasferta" else "Modifica trasferta", "", indietro)
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (ro) Text("Nota spese inviata o trasferta chiusa: non si modifica.", fontSize = 15.sp, color = Tema.grigio)
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Etichetta("Commessa")
                Tendina(commesse, c["commessa"].orEmpty(), !ro) { metti("commessa", it) }
                Text("Prima quelle del server (uguali per tutti); se la tua non c'è, creane una provvisoria: l'ufficio la collega poi a quella giusta.", fontSize = 13.sp, color = Tema.grigio)
            }
            if (nuovaComm && !ro) {
                Card(shape = RoundedCornerShape(12.dp), colors = CardDefaults.cardColors(containerColor = Color(0xFFE7F1FB)), modifier = Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("Nuova commessa provvisoria", fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Color(0xFF1B3F66))
                        OutlinedTextField(c["c_numero"].orEmpty(), { metti("c_numero", it) }, singleLine = true, label = { Text("Numero (es. 23105)") }, modifier = Modifier.fillMaxWidth())
                        if (simile.isNotEmpty()) {
                            Column(Modifier.fillMaxWidth().border(2.dp, VERDE_C, RoundedCornerShape(10.dp)).background(Color.White, RoundedCornerShape(10.dp)).padding(10.dp),
                                verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                Text("C'è già: ${simile["testo"].orEmpty()}" + if (simile["server"] == "1") " (del server)" else "", fontSize = 15.sp, fontWeight = FontWeight.Bold, color = VERDE_C)
                                Button(onClick = { c = c + ("commessa" to simile["uuid"].orEmpty()) + ("c_numero" to ""); errore = "" },
                                    colors = ButtonDefaults.buttonColors(containerColor = VERDE_C), modifier = Modifier.fillMaxWidth()) { Text("Usa questa", fontSize = 16.sp) }
                            }
                        }
                        OutlinedTextField(c["c_cliente"].orEmpty(), { metti("c_cliente", it) }, singleLine = true, label = { Text("Cliente / impianto") }, modifier = Modifier.fillMaxWidth())
                        OutlinedTextField(c["c_luogo"].orEmpty(), { metti("c_luogo", it) }, singleLine = true, label = { Text("Località (es. Chester)") }, modifier = Modifier.fillMaxWidth())
                    }
                }
            }
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Etichetta("Paese (decide valuta e cambio delle spese nuove)")
                Tendina(paesi, c["paese"].orEmpty(), !ro) { metti("paese", it) }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Etichetta("Dal"); CampoGiorno(c["dal"].orEmpty(), "scegli", !ro) { metti("dal", it) }
                }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Etichetta("Al"); CampoGiorno(c["al"].orEmpty(), "in corso", !ro) { metti("al", it) }
                }
            }
            if (!ro && c["al"].orEmpty().isNotEmpty()) TextButton(onClick = { metti("al", "") }) { Text("Ancora in corso (togli la data di ritorno)", fontSize = 14.sp) }
            if (!ro && uuid.isNotEmpty()) TextButton(onClick = { chiediCancella = true }) { Text("Cancella la trasferta", color = Tema.avviso, fontSize = 15.sp) }
        }
        Column(Modifier.fillMaxWidth().background(Color.White).padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (errore.isNotEmpty()) Text(errore, color = Tema.avviso, fontSize = 15.sp)
            if (!ro) Button(
                onClick = {
                    val campi = c + ("commessa" to if (nuovaComm) "" else c["commessa"].orEmpty())
                    Nucleo.esegui("salva_trasferta", *campi.toList().toTypedArray())
                        .onSuccess { fatto(Nucleo.campi(it)["uuid"].orEmpty()) }.onFailure { errore = it.message ?: "" }
                },
                modifier = Modifier.fillMaxWidth().height(56.dp), shape = RoundedCornerShape(14.dp),
            ) { Text(if (uuid.isEmpty()) "Crea la trasferta" else "Salva le modifiche", fontSize = 17.sp) }
        }
    }
}

// ----------------------------------------------------------------------
// Commesse: del server (attive, non si cambiano) e provvisorie
// ----------------------------------------------------------------------

@Composable
fun SchermataCommesse(vai: (Schermo) -> Unit, indietro: () -> Unit) {
    var elenco by remember { mutableStateOf(emptyList<Map<String, String>>()) }
    var aperta by remember { mutableStateOf("") }
    var avviso by remember { mutableStateOf("") }
    fun carica() { elenco = righe("commesse") }
    LaunchedEffect(Unit) { carica() }
    val delServer = elenco.filter { it["server"] == "1" }

    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding()) {
        BarraIndietro("Commesse", "del server e provvisorie", indietro)
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (avviso.isNotEmpty()) Text(avviso, fontSize = 15.sp, color = VERDE_C)
            if (elenco.isEmpty()) Text("Nessuna commessa: arrivano dal server con la sincronizzazione.", fontSize = 16.sp, color = Tema.grigio)
            elenco.forEachIndexed { i, c ->
                val server = c["server"] == "1"
                if (i == 0 || elenco[i - 1]["server"] != c["server"])
                    Text(if (server) "DEL SERVER (ATTIVE)" else "PROVVISORIE (CREATE DA TE)", fontSize = 14.sp, fontWeight = FontWeight.Medium, color = Tema.grigio, modifier = Modifier.padding(top = 6.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    // matita a sinistra, solo sulle provvisorie
                    if (!server) OutlinedButton(onClick = { vai(Schermo.Commessa(c["uuid"].orEmpty())) }, modifier = Modifier.width(52.dp).height(52.dp),
                        contentPadding = PaddingValues(0.dp), shape = RoundedCornerShape(14.dp)) { Icon(Icons.Filled.Edit, "Modifica la commessa", tint = Tema.blu) }
                    Card(shape = RoundedCornerShape(14.dp), colors = CardDefaults.cardColors(containerColor = Color.White), modifier = Modifier.weight(1f)) {
                        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                            Text(c["numero"].orEmpty(), fontSize = 19.sp, fontWeight = FontWeight.Bold)
                            Text(listOf(c["cliente"].orEmpty(), c["luogo"].orEmpty()).filter { it.isNotBlank() }.joinToString(" · ") + if (c["paese"].isNullOrBlank()) "" else " (${c["paese"]})", fontSize = 15.sp)
                            Text(c["uso"].orEmpty(), fontSize = 13.sp, color = Tema.grigio)
                            if (server) Text("Dal server: nome deciso dall'ufficio, qui non si cambia.", fontSize = 13.sp, color = Tema.grigio)
                            else {
                                if (c["simile_nome"].orEmpty().isNotEmpty()) Text("Simile a ${c["simile_nome"]}", fontSize = 13.sp, color = VERDE_C, fontWeight = FontWeight.Bold)
                                if (delServer.isNotEmpty()) OutlinedButton(onClick = { aperta = if (aperta == c["uuid"]) "" else c["uuid"].orEmpty() }) { Text("Collega a una del server…", fontSize = 15.sp) }
                                if (aperta == c["uuid"]) {
                                    Text("Le sue trasferte passano alla commessa scelta e prendono il suo nome.", fontSize = 13.sp, color = Tema.testo)
                                    delServer.forEach { m ->
                                        val consigliata = m["uuid"] == c["simile"]
                                        OutlinedButton(
                                            onClick = {
                                                Nucleo.esegui("collega_commessa", "provvisoria" to c["uuid"].orEmpty(), "master" to m["uuid"].orEmpty())
                                                    .onSuccess { avviso = "«${c["numero"]}» collegata a ${m["numero"]}: le trasferte passano lì."; aperta = ""; carica() }
                                                    .onFailure { avviso = it.message ?: "" }
                                            },
                                            modifier = Modifier.fillMaxWidth(),
                                            border = androidx.compose.foundation.BorderStroke(if (consigliata) 2.dp else 1.dp, if (consigliata) VERDE_C else Color(0xFFB9C0C8)),
                                        ) { Text("${m["numero"]} – ${m["cliente"]}" + if (consigliata) " (simile)" else "", fontSize = 15.sp, modifier = Modifier.fillMaxWidth()) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        Column(Modifier.fillMaxWidth().background(Color.White).padding(16.dp)) {
            Button(onClick = { vai(Schermo.Commessa("")) }, modifier = Modifier.fillMaxWidth().height(56.dp), shape = RoundedCornerShape(14.dp)) {
                Text("+ Nuova commessa provvisoria", fontSize = 17.sp)
            }
        }
    }
}

/** Scheda di una commessa provvisoria (uuid vuoto = nuova). */
@Composable
fun SchermataCommessa(uuid: String, indietro: () -> Unit) {
    var c by remember { mutableStateOf(mapOf("aperta" to "1")) }
    var errore by remember { mutableStateOf("") }
    var simile by remember { mutableStateOf(emptyMap<String, String>()) }
    LaunchedEffect(uuid) { if (uuid.isNotEmpty()) c = Nucleo.esegui("commessa", "uuid" to uuid).map { Nucleo.campi(it) }.getOrDefault(c) }
    LaunchedEffect(c["numero"]) {
        simile = if ((c["numero"] ?: "").isBlank()) emptyMap()
            else Nucleo.esegui("commessa_simile", "numero" to c["numero"].orEmpty()).map { Nucleo.campi(it) }.getOrDefault(emptyMap()).takeIf { it["uuid"] != uuid } ?: emptyMap()
    }
    fun metti(k: String, v: String) { c = c + (k to v); errore = "" }
    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding().imePadding()) {
        BarraIndietro(if (uuid.isEmpty()) "Nuova commessa provvisoria" else "Modifica commessa", "", indietro)
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text("Solo se quella del server non c'è: l'ufficio la collega poi alla commessa giusta.", fontSize = 14.sp, color = Tema.grigio)
            OutlinedTextField(c["numero"].orEmpty(), { metti("numero", it) }, singleLine = true, label = { Text("Numero commessa") }, modifier = Modifier.fillMaxWidth())
            if (simile.isNotEmpty()) Text("C'è già: ${simile["testo"].orEmpty()}" + if (simile["server"] == "1") " (del server): sceglila nella trasferta." else ".", fontSize = 15.sp, color = VERDE_C, fontWeight = FontWeight.Bold)
            OutlinedTextField(c["cliente"].orEmpty(), { metti("cliente", it) }, singleLine = true, label = { Text("Cliente / impianto") }, modifier = Modifier.fillMaxWidth())
            OutlinedTextField(c["luogo"].orEmpty(), { metti("luogo", it) }, singleLine = true, label = { Text("Località") }, modifier = Modifier.fillMaxWidth())
            Row(Modifier.fillMaxWidth().clickable { metti("aperta", if (c["aperta"] == "0") "1" else "0") }, verticalAlignment = Alignment.CenterVertically) {
                Text("Commessa aperta", fontSize = 17.sp, modifier = Modifier.weight(1f))
                Switch(checked = c["aperta"] != "0", onCheckedChange = { metti("aperta", if (it) "1" else "0") })
            }
            Text("Le commesse chiuse non compaiono più nella scelta delle trasferte nuove.", fontSize = 13.sp, color = Tema.grigio)
        }
        Column(Modifier.fillMaxWidth().background(Color.White).padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (errore.isNotEmpty()) Text(errore, color = Tema.avviso, fontSize = 15.sp)
            Button(onClick = { Nucleo.esegui("salva_commessa", *c.toList().toTypedArray()).onSuccess { indietro() }.onFailure { errore = it.message ?: "" } },
                modifier = Modifier.fillMaxWidth().height(56.dp), shape = RoundedCornerShape(14.dp)) { Text("Salva la commessa", fontSize = 17.sp) }
        }
    }
}
