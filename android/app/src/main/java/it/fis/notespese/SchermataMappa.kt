package it.fis.notespese

import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.launch
import org.osmdroid.config.Configuration
import org.osmdroid.events.MapEventsReceiver
import org.osmdroid.tileprovider.tilesource.TileSourceFactory
import org.osmdroid.util.GeoPoint
import org.osmdroid.views.MapView
import org.osmdroid.views.overlay.MapEventsOverlay
import org.osmdroid.views.overlay.Marker
import java.io.File

/**
 * Partenza o arrivo scelti **toccando la mappa** (OpenStreetMap, senza chiavi
 * né costi): la puntina va dove tocchi, sotto si vede l'indirizzo del punto.
 */
@Composable
fun SchermataMappa(e: EditorPercorso, campo: String, iniziale: Indirizzo?, indietro: () -> Unit) {
    val contesto = LocalContext.current
    val scope = rememberCoroutineScope()
    var punto by remember { mutableStateOf(iniziale?.punto ?: e.punto(campo)) }
    /** Il luogo del punto: nome (se c'è), tipo, indirizzo. */
    var luogo by remember { mutableStateOf(iniziale) }
    var cercando by remember { mutableStateOf(false) }
    var ricerca by remember { mutableStateOf("") }
    val trovati = ricercaLuoghi(ricerca)
    var proposte by remember { mutableStateOf(emptyList<Indirizzo>()) }
    LaunchedEffect(trovati.risultati) { proposte = trovati.risultati }
    var errore by remember { mutableStateOf("") }
    var mappa by remember { mutableStateOf<MapView?>(null) }
    val puntina = remember { mutableStateOf<Marker?>(null) }

    fun metti(p: Punto, centra: Boolean, zoom: Double? = null) {
        punto = p
        val m = mappa ?: return
        val g = GeoPoint(p.lat, p.lon)
        val pin = puntina.value ?: Marker(m).also {
            it.setAnchor(Marker.ANCHOR_CENTER, Marker.ANCHOR_BOTTOM)
            it.title = null
            m.overlays.add(it)
            puntina.value = it
        }
        pin.position = g
        if (zoom != null) m.controller.setZoom(zoom)
        if (centra) m.controller.animateTo(g)
        m.invalidate()
    }

    /** Punto toccato: si cerca che luogo è. */
    fun tocca(p: Punto) {
        metti(p, false)
        luogo = null
        cercando = true
        scope.launch { luogo = Mappa.luogo(contesto, p); cercando = false }
    }
    // all'apertura: il luogo da confermare, il punto già scelto, il testo scritto, o l'Italia
    LaunchedEffect(mappa) {
        val m = mappa ?: return@LaunchedEffect
        val p = punto
        if (p != null) {
            metti(p, true, 17.0)
            if (luogo == null) { cercando = true; luogo = Mappa.luogo(contesto, p); cercando = false }
            return@LaunchedEffect
        }
        val testo = e.campi[campo].orEmpty()
        val trovato = if (testo.isNotBlank()) Mappa.cerca(contesto, testo).firstOrNull() else null
        if (trovato != null) { metti(trovato.punto, true, 16.0); luogo = trovato }
        else { m.controller.setZoom(6.0); m.controller.setCenter(GeoPoint(45.6, 9.3)) }
    }
    DisposableEffect(Unit) { onDispose { mappa?.onDetach() } }

    val permesso = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { r ->
        if (r.values.any { it }) scope.launch {
            runCatching { Mappa.qui(contesto) }.onSuccess { metti(it, true, 17.0); tocca(it) }.onFailure { errore = it.message ?: "posizione non disponibile" }
        } else errore = "Senza il permesso di posizione tocca la mappa dove sei."
    }

    Column(Modifier.fillMaxSize().background(Tema.sfondo).systemBarsPadding()) {
        BarraIndietro(if (campo == "arrivo") "Arrivo sulla mappa" else "Partenza sulla mappa", "OpenStreetMap", indietro)
        Column(Modifier.fillMaxWidth().background(Color.White).padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            OutlinedTextField(ricerca, { ricerca = it }, singleLine = true, modifier = Modifier.fillMaxWidth(),
                placeholder = { Text("Cerca un luogo (hotel, azienda, via…)") }, textStyle = LocalTextStyle.current.copy(fontSize = 16.sp))
            if (trovati.cerca && proposte.isEmpty()) Text("Cerco…", fontSize = 13.sp, color = Tema.grigio)
            if (trovati.finita && proposte.isEmpty() && ricerca.trim().length >= 3) Text("Nessun luogo trovato", fontSize = 13.sp, color = Tema.grigio)
            if (proposte.isNotEmpty()) Card(shape = RoundedCornerShape(10.dp), colors = CardDefaults.cardColors(containerColor = Color.White), elevation = CardDefaults.cardElevation(3.dp)) {
                proposte.forEach { p ->
                    Column(Modifier.fillMaxWidth().clickable {
                        ricerca = ""; proposte = emptyList(); luogo = p; metti(p.punto, true, 17.0)
                    }.padding(horizontal = 12.dp, vertical = 8.dp)) {
                        Text(p.nome, fontSize = 16.sp, fontWeight = FontWeight.Medium)
                        val sotto = listOf(p.tipo, p.dove).filter { it.isNotBlank() }.joinToString(" · ")
                        if (sotto.isNotBlank()) Text(sotto, fontSize = 13.sp, color = Tema.grigio)
                    }
                    HorizontalDivider(color = Color(0xFFE3E7EC))
                }
            }
            Text("Oppure tocca la mappa dove ${if (campo == "arrivo") "arrivi" else "parti"}: la puntina si sposta lì. Due dita per ingrandire.", fontSize = 14.sp, color = Tema.grigio)
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            AndroidView(
                modifier = Modifier.fillMaxSize(),
                factory = { ctx ->
                    Configuration.getInstance().apply {
                        userAgentValue = "NoteSpeseFIS/${ctx.packageName}"
                        osmdroidBasePath = File(ctx.cacheDir, "osmdroid")
                        osmdroidTileCache = File(ctx.cacheDir, "osmdroid/tiles")
                    }
                    MapView(ctx).apply {
                        setTileSource(TileSourceFactory.MAPNIK)
                        setMultiTouchControls(true)
                        overlays.add(MapEventsOverlay(object : MapEventsReceiver {
                            override fun singleTapConfirmedHelper(p: GeoPoint): Boolean { tocca(Punto(p.latitude, p.longitude)); return true }
                            override fun longPressHelper(p: GeoPoint): Boolean = false
                        }))
                        mappa = this
                    }
                },
            )
            OutlinedButton(
                onClick = { permesso.launch(arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION)) },
                colors = ButtonDefaults.outlinedButtonColors(containerColor = Color.White),
                modifier = Modifier.align(Alignment.TopEnd).padding(12.dp),
            ) { Text("Dove sono", fontSize = 14.sp) }
            Text("© OpenStreetMap", fontSize = 11.sp, color = Tema.grigio,
                modifier = Modifier.align(Alignment.BottomStart).background(Color(0xCCFFFFFF)).padding(horizontal = 6.dp, vertical = 2.dp))
        }
        Column(Modifier.fillMaxWidth().background(Color.White).padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text("Punto scelto", fontSize = 13.sp, color = Tema.grigio)
            val l = luogo
            when {
                punto == null -> Text("Cerca un luogo o tocca la mappa", fontSize = 17.sp)
                cercando || l == null -> Text("Cerco che luogo è…", fontSize = 17.sp, color = Tema.grigio)
                else -> {
                    Text(l.nome, fontSize = 18.sp, fontWeight = FontWeight.Bold)
                    val sotto = listOf(l.tipo, l.dove).filter { it.isNotBlank() }.joinToString(" · ")
                    if (sotto.isNotBlank()) Text(sotto, fontSize = 15.sp, color = Tema.testo)
                }
            }
            if (errore.isNotEmpty()) Text(errore, color = Tema.avviso, fontSize = 14.sp)
            Button(
                onClick = { val p = punto; val x = luogo; if (p != null && x != null) { e.scegli(campo, x.completo, p); indietro() } },
                enabled = punto != null && luogo != null && !cercando,
                modifier = Modifier.fillMaxWidth().height(56.dp), shape = RoundedCornerShape(14.dp),
            ) { Text("Usa questo punto", fontSize = 17.sp) }
        }
    }
}
