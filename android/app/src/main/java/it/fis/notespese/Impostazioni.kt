package it.fis.notespese

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private val VERDE = Color(0xFF1E5E2E)

@Composable
private fun Titoletto(t: String) = Text(t, fontSize = 13.sp, color = Tema.grigio, fontWeight = FontWeight.Bold, modifier = Modifier.padding(top = 8.dp))

@Composable
private fun Riquadro(contenuto: @Composable ColumnScope.() -> Unit) {
    Card(shape = RoundedCornerShape(14.dp), colors = CardDefaults.cardColors(containerColor = Color.White), modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp), content = contenuto)
    }
}

// ----------------------------------------------------------------------
// Rimborsi: le note inviate e il loro rimborso
// ----------------------------------------------------------------------

@Composable
fun SchermataRimborsi(indietro: () -> Unit) {
    var tot by remember { mutableStateOf(emptyMap<String, String>()) }
    var note by remember { mutableStateOf(emptyList<Map<String, String>>()) }
    var errore by remember { mutableStateOf("") }
    fun carica() {
        val r = Nucleo.esegui("rimborsi").getOrDefault("").lines().filter { it.isNotBlank() }.map { Nucleo.campi(it) }
        tot = r.firstOrNull() ?: emptyMap(); note = r.drop(1)
    }
    LaunchedEffect(Unit) { carica() }

    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding()) {
        BarraIndietro("Rimborsi", "note spese inviate", indietro)
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for ((chiave, nome, colore) in listOf(Triple("attesa", "In attesa", Tema.blu), Triple("verificare", "Da verificare", ARANCIO), Triple("ricevuti", "Ricevuti", VERDE))) {
                    Card(shape = RoundedCornerShape(12.dp), colors = CardDefaults.cardColors(containerColor = Color.White), modifier = Modifier.weight(1f)) {
                        Column(Modifier.padding(10.dp)) {
                            Text(nome, fontSize = 13.sp, color = Tema.grigio)
                            Text(tot[chiave].orEmpty(), fontSize = 16.sp, fontWeight = FontWeight.Bold, color = colore)
                        }
                    }
                }
            }
            if (note.isEmpty()) Text("Nessuna nota spese inviata.", fontSize = 16.sp, color = Tema.grigio)
            note.forEach { n ->
                Riquadro {
                    Row(Modifier.fillMaxWidth()) {
                        Text(n["nome"].orEmpty(), fontSize = 17.sp, fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f))
                        if (n["zero"] == "1") Text(n["importo"].orEmpty(), fontSize = 15.sp, color = Tema.grigio)
                        else Text(n["importo"].orEmpty(), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Tema.blu)
                    }
                    Text("${n["periodo"].orEmpty()} · inviata il ${n["inviata"].orEmpty()}", fontSize = 14.sp, color = Tema.grigio)
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        val stato = n["stato"].orEmpty()
                        val ricevuto = n["ricevuto"].orEmpty()
                        val (testo, colore) = when {
                            ricevuto.isNotEmpty() -> "Ricevuto il $ricevuto" to VERDE
                            stato == "Rimborsata" -> "Rimborsata dall'amministrazione: è arrivato?" to ARANCIO
                            stato == "Respinta" -> "Respinta" + (n["motivo"]?.takeIf { it.isNotBlank() }?.let { ": «$it»" } ?: "") to Tema.avviso
                            else -> stato to Tema.blu
                        }
                        Text(testo, fontSize = 15.sp, color = colore, fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f))
                        if (n["verificabile"] == "1") {
                            val si = ricevuto.isEmpty()
                            OutlinedButton(onClick = {
                                Nucleo.esegui("ricevuto", "trasferta" to n["trasferta"].orEmpty(), "si" to if (si) "1" else "0")
                                    .onSuccess { carica() }.onFailure { errore = it.message ?: "" }
                            }) { Text(if (si) "Ricevuto?" else "Non ancora", fontSize = 14.sp) }
                        }
                    }
                }
            }
            if (errore.isNotEmpty()) Text(errore, color = Tema.avviso, fontSize = 15.sp)
            Text("Quando il rimborso arriva (es. in busta paga) tocca «Ricevuto?»: resta segnato anche sul PC.", fontSize = 14.sp, color = Tema.grigio)
        }
    }
}

// ----------------------------------------------------------------------
// Impostazioni
// ----------------------------------------------------------------------

@Composable
fun SchermataImpostazioni(indietro: () -> Unit) {
    val scope = rememberCoroutineScope()
    var base by remember { mutableStateOf(emptyMap<String, String>()) }
    var voci by remember { mutableStateOf(emptyList<Map<String, String>>()) }
    var errore by remember { mutableStateOf("") }
    var esitoSincro by remember { mutableStateOf("") }
    var sincronizzo by remember { mutableStateOf(false) }
    var cambiaServer by remember { mutableStateOf(false) }
    var server by remember { mutableStateOf("") }
    var email by remember { mutableStateOf("") }
    var nomeWa by remember { mutableStateOf("") }
    var numeroWa by remember { mutableStateOf("") }
    // festivo nuovo: di base il patrono della sede (Sant'Ambrogio, 7 dicembre), come sul PC
    var festaNome by remember { mutableStateOf("Sant'Ambrogio") }
    var festaGiorno by remember { mutableStateOf(Triple(7, 12, java.util.Calendar.getInstance().get(java.util.Calendar.YEAR))) }
    var festaOgniAnno by remember { mutableStateOf(true) }
    val contesto = androidx.compose.ui.platform.LocalContext.current
    fun carica() {
        val r = Nucleo.esegui("impostazioni").getOrDefault("").lines().filter { it.isNotBlank() }.map { Nucleo.campi(it) }
        base = r.firstOrNull() ?: emptyMap(); voci = r.drop(1)
    }
    LaunchedEffect(Unit) { carica() }
    fun esito(r: Result<String>, poi: () -> Unit = {}) { r.onSuccess { errore = ""; poi(); carica() }.onFailure { errore = it.message ?: "" } }

    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding().imePadding()) {
        BarraIndietro("Impostazioni", "", indietro)
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (errore.isNotEmpty()) Text(errore, color = Tema.avviso, fontSize = 15.sp)

            Titoletto("QUESTO TELEFONO")
            Riquadro {
                Row { Text("Persona", fontSize = 15.sp, color = Tema.grigio, modifier = Modifier.width(96.dp)); Text(base["persona"].orEmpty(), fontSize = 16.sp, fontWeight = FontWeight.Medium) }
                Row { Text("Server", fontSize = 15.sp, color = Tema.grigio, modifier = Modifier.width(96.dp)); Text(base["server"].orEmpty(), fontSize = 16.sp) }
                Text("La persona la decide l'ufficio con l'attivazione: qui non si cambia.", fontSize = 13.sp, color = Tema.grigio)
                if (!cambiaServer) TextButton(onClick = { server = base["server"].orEmpty(); cambiaServer = true }, contentPadding = PaddingValues(0.dp)) {
                    Text("Cambia l'indirizzo del server", fontSize = 14.sp)
                } else {
                    OutlinedTextField(server, { server = it }, singleLine = true, label = { Text("Indirizzo del server") }, modifier = Modifier.fillMaxWidth(),
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri))
                    Text("Solo se l'ufficio ti dà un indirizzo nuovo (o per le prove: http://localhost:8080 con il cavo). L'attivazione resta quella.", fontSize = 13.sp, color = Tema.grigio)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(onClick = { cambiaServer = false }) { Text("Annulla") }
                        Button(onClick = { esito(Nucleo.esegui("imposta_server", "server" to server)) { cambiaServer = false } }) { Text("Salva") }
                    }
                }
            }

            Titoletto("SINCRONIZZAZIONE CON IL PC (attraverso il server)")
            Riquadro {
                if (esitoSincro.isNotEmpty()) Text(esitoSincro, fontSize = 15.sp)
                Button(onClick = {
                    sincronizzo = true
                    scope.launch {
                        val r = withContext(Dispatchers.IO) { Nucleo.esegui("sincronizza") }
                        sincronizzo = false
                        esitoSincro = Avvio.esito(r)
                        carica()
                    }
                }, enabled = !sincronizzo, modifier = Modifier.fillMaxWidth()) { Text(if (sincronizzo) "Sincronizzazione in corso…" else "Sincronizza adesso", fontSize = 16.sp) }
                Text("Si fa da sola quando apri l'app, se il server è raggiungibile.", fontSize = 13.sp, color = Tema.grigio)
            }

            Titoletto("LA MIA AUTO (dal PC)")
            Riquadro {
                if (base["auto"].isNullOrEmpty()) Text("Nessuna auto: si mette sul PC (Impostazioni › Auto propria e tabelle ACI).", fontSize = 15.sp, color = Tema.grigio)
                else {
                    Text(base["auto"].orEmpty(), fontSize = 16.sp, fontWeight = FontWeight.Medium)
                    if (base["tariffa"].orEmpty().isNotEmpty()) Text("Tariffa ACI ${base["tariffa"]} €/km", fontSize = 15.sp)
                    if (base["nota_auto"].orEmpty().isNotEmpty()) Text(base["nota_auto"].orEmpty(), fontSize = 13.sp, color = Tema.grigio)
                    val altre = base["altre_auto"]?.toIntOrNull() ?: 0
                    if (altre > 0) Text(if (altre == 1) "C'è anche un'altra auto: si sceglie nel percorso." else "Ci sono anche altre $altre auto: si scelgono nel percorso.", fontSize = 13.sp, color = Tema.grigio)
                }
                Text("Auto e tabelle ACI si gestiscono sul PC: qui arrivano con la sincronizzazione.", fontSize = 13.sp, color = Tema.grigio)
            }

            Titoletto("CARTE AZIENDALI (dal PC)")
            Riquadro {
                val carte = voci.filter { it["tipo"] == "carta" }
                if (carte.isEmpty()) Text("Nessuna carta: si mette sul PC (Impostazioni › Carte aziendali), o arriva importando l'estratto conto.", fontSize = 15.sp, color = Tema.grigio)
                carte.forEach { c ->
                    Row { Text("**** **** **** ${c["valore"].orEmpty()}", fontSize = 16.sp, fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f)); Text(c["nome"].orEmpty(), fontSize = 14.sp, color = Tema.grigio) }
                }
                Text("Dalla ricevuta del POS l'app capisce da sola se hai pagato con una di queste (carta aziendale) o con una tua (da rimborsare).", fontSize = 13.sp, color = Tema.grigio)
            }

            Titoletto("FESTIVI AZIENDALI")
            Riquadro {
                val elenco = voci.filter { it["tipo"] == "festivo" }
                if (elenco.isEmpty()) Text("Nessun festivo in più.", fontSize = 15.sp, color = Tema.grigio)
                elenco.forEach { f ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(f["nome"].orEmpty(), fontSize = 16.sp, fontWeight = FontWeight.Medium)
                            Text(f["quando"].orEmpty(), fontSize = 14.sp, color = Tema.grigio)
                        }
                        IconButton(onClick = { esito(Nucleo.esegui("festivo_togli", "uuid" to f["valore"].orEmpty())) }) { Icon(Icons.Filled.Close, "Togli il festivo", tint = Tema.grigio) }
                    }
                }
                OutlinedTextField(festaNome, { festaNome = it }, singleLine = true, label = { Text("Festa (es. Sant'Ambrogio)") }, modifier = Modifier.fillMaxWidth())
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    val (g, m, a) = festaGiorno
                    OutlinedButton(onClick = {
                        android.app.DatePickerDialog(contesto, { _, aa, mm, gg -> festaGiorno = Triple(gg, mm + 1, aa) }, a, m - 1, g).show()
                    }, modifier = Modifier.weight(1f)) {
                        Text(if (festaOgniAnno) "%02d/%02d".format(g, m) else "%02d/%02d/%04d".format(g, m, a), fontSize = 16.sp, color = Tema.testo)
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(festaOgniAnno, { festaOgniAnno = it })
                        Text("Ogni anno", fontSize = 15.sp)
                    }
                }
                OutlinedButton(onClick = {
                    val (g, m, a) = festaGiorno
                    esito(Nucleo.esegui("festivo_aggiungi", "giorno" to "$g", "mese" to "$m", "anno" to "$a",
                        "ogni_anno" to if (festaOgniAnno) "1" else "0", "descrizione" to festaNome)) { festaNome = "" }
                }, enabled = festaNome.isNotBlank(), modifier = Modifier.fillMaxWidth()) { Text("Aggiungi il festivo") }
                Text("Giorni di festa in più rispetto a quelli nazionali (il patrono della sede, una chiusura aziendale): contano come festivi. Sono gli stessi del PC.", fontSize = 13.sp, color = Tema.grigio)
            }

            Titoletto("INVIO DELLA NOTA SPESE PER EMAIL")
            Riquadro {
                val elenco = voci.filter { it["tipo"] == "email" }
                if (elenco.isEmpty()) Text("Nessun indirizzo.", fontSize = 15.sp, color = Tema.grigio)
                elenco.forEach { e ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(e["valore"].orEmpty(), fontSize = 16.sp, modifier = Modifier.weight(1f))
                        IconButton(onClick = { esito(Nucleo.esegui("togli", "tipo" to "email", "valore" to e["valore"].orEmpty())) }) { Icon(Icons.Filled.Close, "Togli l'indirizzo", tint = Tema.grigio) }
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(email, { email = it }, singleLine = true, placeholder = { Text("nome@azienda.it") }, modifier = Modifier.weight(1f),
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email))
                    OutlinedButton(onClick = { esito(Nucleo.esegui("email_aggiungi", "email" to email)) { email = "" } }, enabled = email.isNotBlank()) { Text("Aggiungi") }
                }
                Text("Quando mandi il PDF per email, questi indirizzi sono già scritti nella mail.", fontSize = 13.sp, color = Tema.grigio)
            }

            Titoletto("INVIO DELLA NOTA SPESE CON WHATSAPP")
            Riquadro {
                val elenco = voci.filter { it["tipo"] == "whatsapp" }
                if (elenco.isEmpty()) Text("Nessun contatto.", fontSize = 15.sp, color = Tema.grigio)
                elenco.forEach { w ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(w["nome"].orEmpty(), fontSize = 16.sp, fontWeight = FontWeight.Medium)
                            Text(w["numero"].orEmpty(), fontSize = 14.sp, color = Tema.grigio)
                        }
                        IconButton(onClick = { esito(Nucleo.esegui("togli", "tipo" to "whatsapp", "valore" to w["valore"].orEmpty())) }) { Icon(Icons.Filled.Close, "Togli il contatto", tint = Tema.grigio) }
                    }
                }
                OutlinedTextField(nomeWa, { nomeWa = it }, singleLine = true, placeholder = { Text("Nome (es. Ufficio amministrazione)") }, modifier = Modifier.fillMaxWidth())
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(numeroWa, { numeroWa = it }, singleLine = true, placeholder = { Text("+39 …") }, modifier = Modifier.weight(1f),
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Phone))
                    OutlinedButton(onClick = { esito(Nucleo.esegui("whatsapp_aggiungi", "nome" to nomeWa, "numero" to numeroWa)) { nomeWa = ""; numeroWa = "" } }, enabled = numeroWa.isNotBlank()) { Text("Aggiungi") }
                }
                Text("WhatsApp si apre sulla chat con il PDF già allegato: l'invio lo confermi tu in WhatsApp.", fontSize = 13.sp, color = Tema.grigio)
            }
            Spacer(Modifier.height(12.dp))
        }
    }
}

/** Indirizzi email e contatti WhatsApp salvati (per l'invio del PDF). */
fun destinatariSalvati(): Pair<List<String>, List<Pair<String, String>>> {
    val voci = Nucleo.esegui("impostazioni").getOrDefault("").lines().drop(1).filter { it.isNotBlank() }.map { Nucleo.campi(it) }
    return voci.filter { it["tipo"] == "email" }.map { it["valore"].orEmpty() } to
        voci.filter { it["tipo"] == "whatsapp" }.map { it["nome"].orEmpty() to it["numero"].orEmpty() }
}
