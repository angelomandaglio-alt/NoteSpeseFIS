package it.fis.notespese

import android.content.Intent
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver

private val ARANCIO_SCURO = Color(0xFF8A3F00)
private val ARANCIO_BORDO = Color(0xFFE8892B)

fun pagamentiDaAssegnare(): List<Map<String, String>> =
    Nucleo.esegui("da_assegnare").getOrDefault("").lines().filter { it.isNotBlank() }.map { Nucleo.campi(it) }

/** Riquadro arancione in cima alle trasferte. */
@Composable
fun RiquadroDaAssegnare(n: Int, apri: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().background(Color(0xFFFFF8EE), RoundedCornerShape(16.dp)).border(2.dp, ARANCIO_BORDO, RoundedCornerShape(16.dp)).clickable { apri() }.padding(horizontal = 16.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text("Da assegnare: ${if (n == 1) "1 spesa" else "$n spese"}", fontSize = 19.sp, fontWeight = FontWeight.Bold, color = ARANCIO_SCURO)
            Text("Pagamenti con Google Wallet in attesa: scegli la trasferta", fontSize = 15.sp, color = Tema.testo)
        }
        Icon(Icone.avanti, null, tint = ARANCIO_SCURO, modifier = Modifier.size(22.dp))
    }
}

/** «Da assegnare»: pagamenti con Wallet da mettere in una trasferta. */
@Composable
fun SchermataDaAssegnare(vai: (Schermo) -> Unit, indietro: () -> Unit) {
    var elenco by remember { mutableStateOf(pagamentiDaAssegnare()) }
    var trasferte by remember { mutableStateOf(emptyList<Trasferta>()) }
    var aperto by remember { mutableStateOf("") }
    var errore by remember { mutableStateOf("") }
    var avviso by remember { mutableStateOf("") }
    LaunchedEffect(Unit) { trasferte = Nucleo.esegui("trasferte").map { leggiTrasferte(it) }.getOrDefault(emptyList()).filter { it.modificabile } }
    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding()) {
        BarraApp("Da assegnare", "pagamenti con Google Wallet", indietro)
        LazyColumn(Modifier.weight(1f).padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(10.dp), contentPadding = PaddingValues(top = 12.dp, bottom = 16.dp)) {
            item { Text("Spese pagate con la carta aziendale e registrate da Google Wallet. Restano qui finché non le metti in una trasferta: lì si fotografa lo scontrino e si controllano.", fontSize = 15.sp, color = GRIGIO_SCURO) }
            if (avviso.isNotEmpty()) item { Text(avviso, fontSize = 15.sp, color = Tema.ok) }
            if (errore.isNotEmpty()) item { Text(errore, fontSize = 15.sp, color = Tema.avviso) }
            if (elenco.isEmpty()) item { Text("Niente da assegnare.", fontSize = 16.sp, color = Tema.grigio, modifier = Modifier.fillMaxWidth().padding(vertical = 32.dp)) }
            items(elenco, key = { it["uuid"].orEmpty() }) { p ->
                val uuid = p["uuid"].orEmpty()
                Card(shape = RoundedCornerShape(14.dp), colors = CardDefaults.cardColors(containerColor = Color.White), elevation = CardDefaults.cardElevation(1.dp), modifier = Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(horizontal = 14.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                Text(p["esercente"].orEmpty().ifBlank { "(senza nome)" }, fontSize = 19.sp, fontWeight = FontWeight.Medium)
                                Text("${giornoTitolo(p["data"].orEmpty())} · ${p["ora"].orEmpty()}" + p["carta"].orEmpty().let { if (it.isEmpty()) "" else " · carta aziendale ••$it" },
                                    fontSize = 14.sp, color = Tema.grigio)
                            }
                            Text("${p["importo"]} ${p["valuta"]}", fontSize = 18.sp, fontWeight = FontWeight.Bold)
                        }
                        if (aperto != uuid) {
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(onClick = { aperto = uuid; errore = "" }, modifier = Modifier.weight(1f).height(48.dp), shape = RoundedCornerShape(10.dp)) {
                                    Text("Assegna a una trasferta…", fontSize = 16.sp, fontWeight = FontWeight.Medium)
                                }
                                OutlinedButton(onClick = {
                                    Nucleo.esegui("scarta_pagamento", "uuid" to uuid).onSuccess {
                                        elenco = pagamentiDaAssegnare(); avviso = "Tolta: non finisce in nessuna nota spese"
                                    }.onFailure { errore = it.message ?: "" }
                                }, modifier = Modifier.height(48.dp), shape = RoundedCornerShape(10.dp), border = BorderStroke(1.dp, Color(0xFFB9C0C8)),
                                    contentPadding = PaddingValues(horizontal = 14.dp)) { Text("Non è di lavoro", fontSize = 15.sp, color = GRIGIO_SCURO) }
                            }
                        } else {
                            Text("In quale trasferta? (la commessa è quella della trasferta)", fontSize = 14.sp, color = GRIGIO_SCURO)
                            if (trasferte.isEmpty()) Text("Nessuna trasferta aperta: creane una dall'elenco delle trasferte.", fontSize = 14.sp, color = Tema.grigio)
                            trasferte.forEach { t ->
                                val quel = t.contiene(p["data"].orEmpty())
                                OutlinedButton(
                                    onClick = {
                                        Nucleo.esegui("assegna_pagamento", "uuid" to uuid, "trasferta" to t.uuid).onSuccess { r ->
                                            aperto = ""; elenco = pagamentiDaAssegnare()
                                            // si apre la spesa: ora si fotografa lo scontrino
                                            EditorSpesa.apri(Nucleo.campi(r)["spesa"].orEmpty()).onSuccess { vai(Schermo.Spesa(it)) }
                                        }.onFailure { errore = it.message ?: "" }
                                    },
                                    modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp), shape = RoundedCornerShape(10.dp),
                                    border = BorderStroke(if (quel) 2.dp else 1.dp, if (quel) Tema.ok else Color(0xFFB9C0C8)),
                                    contentPadding = PaddingValues(horizontal = 12.dp),
                                ) {
                                    Text("${t.commessa} - ${t.luogo.ifBlank { t.paese }} (${t.paese})", fontSize = 16.sp, color = Tema.testo, modifier = Modifier.weight(1f))
                                    if (quel) Text("quel giorno eri qui", fontSize = 13.sp, fontWeight = FontWeight.Bold, color = Tema.ok)
                                }
                            }
                            TextButton(onClick = { aperto = "" }) { Text("Annulla", fontSize = 15.sp) }
                        }
                    }
                }
            }
        }
    }
}

/** Sezione delle impostazioni: pagamenti con Google Wallet. */
@Composable
fun SezioneWallet() {
    val c = LocalContext.current
    var stato by remember { mutableStateOf(emptyMap<String, String>()) }
    var permesso by remember { mutableStateOf(WalletAscolto.permesso(c)) }
    fun ricarica() { stato = Nucleo.esegui("wallet_stato").map { Nucleo.campi(it) }.getOrDefault(emptyMap()); permesso = WalletAscolto.permesso(c) }
    // tornando dalle impostazioni di Android si rilegge il permesso
    val ciclo = LocalLifecycleOwner.current
    DisposableEffect(ciclo) {
        val o = LifecycleEventObserver { _, e -> if (e == Lifecycle.Event.ON_RESUME) ricarica() }
        ciclo.lifecycle.addObserver(o)
        onDispose { ciclo.lifecycle.removeObserver(o) }
    }
    val chiediNotifiche = androidx.activity.compose.rememberLauncherForActivityResult(androidx.activity.result.contract.ActivityResultContracts.RequestPermission()) { }
    val attivo = stato["attivo"] == "1"
    Column(Modifier.fillMaxWidth().background(Color.White, RoundedCornerShape(14.dp)).padding(horizontal = 16.dp, vertical = 14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(Modifier.fillMaxWidth().clickable {
            val nuovo = !attivo
            Nucleo.esegui("wallet_attiva", "valore" to if (nuovo) "1" else "0")
            if (nuovo) {
                if (android.os.Build.VERSION.SDK_INT >= 33) chiediNotifiche.launch(android.Manifest.permission.POST_NOTIFICATIONS)
                if (!WalletAscolto.permesso(c)) c.startActivity(Intent(android.provider.Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
            }
            ricarica()
        }, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Text("Registra da solo i pagamenti con la carta aziendale", fontSize = 17.sp, modifier = Modifier.weight(1f))
            Switch(checked = attivo, onCheckedChange = null)
        }
        Text(
            when {
                !attivo -> "Spento: le spese pagate col telefono le inserisci tu."
                permesso -> "Attivo: permesso di leggere le notifiche concesso."
                else -> "Manca il permesso: tocca qui e attiva «Note Spese» nell'elenco di Android."
            },
            fontSize = 15.sp, color = if (attivo && permesso) Tema.ok else if (attivo) Tema.avviso else Tema.grigio,
            modifier = Modifier.clickable(enabled = attivo && !permesso) { c.startActivity(Intent(android.provider.Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)) },
        )
        Text("Quando paghi col telefono, Google Wallet manda una notifica: l'app la legge e mette la spesa (importo, esercente, ora) in «Da assegnare», in cima alle trasferte: da lì la metti tu nella trasferta giusta. Solo le carte aziendali (Impostazioni del PC › Carte aziendali): i pagamenti con le tue carte personali non li guarda.",
            fontSize = 14.sp, color = Tema.grigio)
        if (stato["non_letta"].orEmpty().isNotEmpty()) Text("Ultima notifica di Wallet non riconosciuta: «${stato["non_letta"]}». Se era un pagamento, manda questo testo a chi segue il programma.",
            fontSize = 13.sp, color = Tema.avviso)
    }
}
