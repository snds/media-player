// Hand-written. src/main/kotlin/ds/tokens/DSTokens.kt is generated from tokens/src.
// Versions match spikes/core-runtime/android. Needs JDK 21, Gradle 9.8.2 and Android SDK platform 37.
plugins {
    id("com.android.library") version "9.5.0"
    // Also pins the Kotlin version: Compose 1.12 needs 2.4, and AGP alone would bring an older compiler.
    id("org.jetbrains.kotlin.plugin.compose") version "2.4.21"
}

android {
    namespace = "ds.tokens"
    compileSdk = 37
    defaultConfig {
        minSdk = 28
    }
    buildFeatures { compose = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    // api: the module's public types are Compose types, so apps need them on their compile path.
    api(platform("androidx.compose:compose-bom:2026.09.00"))
    api("androidx.compose.ui:ui-graphics")
    api("androidx.compose.ui:ui-text")
    api("androidx.compose.ui:ui-unit")
    api("androidx.compose.animation:animation-core")
    // The Compose compiler plugin refuses to run without this. The four above bring it only at run time.
    implementation("androidx.compose.runtime:runtime")
}
