// Throwaway test app for AND-002. Java only. Native libraries come from scripts/build-app.sh.
// Media3's decoder_ffmpeg Java classes are compiled from the 1.11.1 source, unchanged. The module isn't on Maven.
plugins {
    id("com.android.application")
}

android {
    namespace = "design.snds.spike.mpv"
    compileSdk = 37
    defaultConfig {
        applicationId = "design.snds.spike.mpv"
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
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    sourceSets["main"].apply {
        java.directories.add("../../src/media3/libraries/decoder_ffmpeg/src/main/java")
        jniLibs.directories.add("../../build/jniLibs")
    }
    splits {
        abi {
            isEnable = true
            reset()
            include("arm64-v8a", "armeabi-v7a")
            isUniversalApk = false
        }
    }
    packaging {
        jniLibs {
            useLegacyPackaging = false      // Stored uncompressed and page-aligned in the APK.
            keepDebugSymbols += "**/*.so"   // build-app.sh strips them already.
        }
    }
    // Media3 marks its API unstable through lint. This is a spike.
    lint { checkReleaseBuilds = false }
}

dependencies {
    implementation("androidx.media3:media3-exoplayer:1.11.1")
    implementation("androidx.media3:media3-decoder:1.11.1")
    implementation("androidx.annotation:annotation:1.9.1")
    compileOnly("org.checkerframework:checker-qual:3.49.0")
    compileOnly("com.google.errorprone:error_prone_annotations:2.36.0")
}
