plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "app.trackerplayer"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    defaultConfig {
        applicationId = "app.trackerplayer"
        minSdk = 29
        targetSdk = 36
        versionCode = 6
        versionName = "2.2.1"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    signingConfigs {
        // the key never goes in the code: without it the build is signed with a test key
        System.getenv("TP_KEYSTORE")?.takeIf { it.isNotEmpty() }?.let { file ->
            create("release") {
                storeFile = file(file)
                storePassword = System.getenv("TP_KEYSTORE_PASSWORD")
                keyAlias = "trackerplayer"
                keyPassword = System.getenv("TP_KEYSTORE_PASSWORD")
            }
        }
    }
    buildTypes {
        debug {
            // only the test build can use a pretend site (tools/fake-site.py)
            applicationIdSuffix = ".test"
            buildConfigField("String", "SITE", "\"${System.getenv("TP_SITE") ?: "https://trackerplayer.duckdns.org"}\"")
        }
        release {
            buildConfigField("String", "SITE", "\"https://trackerplayer.duckdns.org\"")
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
        }
    }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
    buildFeatures { compose = true; buildConfig = true }
}

dependencies {
    val compose = platform("androidx.compose:compose-bom:2026.12.00")
    implementation(compose)
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.media3:media3-exoplayer:1.11.2")
    implementation("androidx.media3:media3-session:1.11.2")
    implementation("io.coil-kt.coil3:coil-compose:3.7.0")
    implementation("io.coil-kt.coil3:coil-network-okhttp:3.7.0")
    implementation("com.squareup.okhttp3:okhttp:5.5.1")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.12.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.uiautomator:uiautomator:2.3.0")
}
