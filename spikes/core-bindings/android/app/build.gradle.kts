plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "design.snds.spike"
    compileSdk = 37
    defaultConfig {
        applicationId = "design.snds.spike"
        minSdk = 28
        targetSdk = 36
        versionCode = 1
        versionName = "0.0.1"
    }
    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("debug")
        }
    }
    buildFeatures { compose = true }
    sourceSets["main"].apply {
        kotlin.srcDir("../../gen/kotlin")
        kotlin.srcDir("../../kotlin/shared")
        jniLibs.srcDir("../../build/jniLibs")
    }
    packaging { jniLibs.useLegacyPackaging = false }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.09.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("net.java.dev.jna:jna:5.19.1@aar")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")
}
