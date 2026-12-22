plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "it.fis.notespese"
    compileSdk = 35

    defaultConfig {
        // le stesse architetture della libreria comune in Rust
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64") }
        applicationId = "it.fis.notespese"
        minSdk = 26
        targetSdk = 35
        versionCode = 37
        versionName = "1.2.1"
    }

    // chiave fissa per le prove: ogni nuova versione si installa sopra la vecchia
    signingConfigs {
        getByName("debug") {
            storeFile = file("debug.keystore")
            storePassword = "android"
            keyAlias = "androiddebugkey"
            keyPassword = "android"
        }
    }

    buildFeatures { compose = true }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
}

dependencies {
    val bom = platform("androidx.compose:compose-bom:2024.12.01")
    implementation(bom)
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
    // lettore dei QR di Google Play: apre la sua fotocamera, nessun permesso da chiedere
    implementation("com.google.android.gms:play-services-code-scanner:16.1.0")
    // testo degli scontrini letto sul telefono (modello di Google Play)
    implementation("com.google.android.gms:play-services-mlkit-text-recognition:19.0.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-play-services:1.9.0")
    implementation("androidx.exifinterface:exifinterface:1.3.7")
    // ritaglio dello scontrino: bordi, prospettiva, angoli (scanner di Google Play)
    implementation("com.google.android.gms:play-services-mlkit-document-scanner:16.0.0-beta1")
    // «Parto da qui» nei percorsi in auto
    implementation("com.google.android.gms:play-services-location:21.3.0")
    // mappa per scegliere partenza e arrivo (OpenStreetMap, senza chiavi)
    implementation("org.osmdroid:osmdroid-android:6.1.20")
    // lettura degli scontrini in cirillico (Tesseract, come sul PC; lingue russo e inglese nell'app)
    implementation("cz.adaptech.tesseract4android:tesseract4android:4.8.0")
    implementation("androidx.compose.material:material-icons-core")
    // collegamento sicuro fuori sede: WireGuard dentro l'app (libreria ufficiale)
    implementation("com.wireguard.android:tunnel:1.0.20230706")
}
