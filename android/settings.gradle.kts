pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
        // Tesseract per Android (lettura del cirillico)
        maven { url = uri("https://jitpack.io") }
    }
}
rootProject.name = "NoteSpeseFIS"
include(":app")
