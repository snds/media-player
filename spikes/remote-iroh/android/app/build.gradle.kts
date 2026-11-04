plugins {
    id("com.android.application")
}

android {
    namespace = "design.snds.spike.iroh"
    compileSdk = 37
    defaultConfig {
        applicationId = "design.snds.spike.iroh"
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
    sourceSets["main"].apply {
        kotlin.srcDir("../../gen/kotlin")
        jniLibs.srcDir("../../build/jniLibs")
    }
    packaging { jniLibs.useLegacyPackaging = false }
}

dependencies {
    implementation("net.java.dev.jna:jna:5.19.1@aar")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")
}
