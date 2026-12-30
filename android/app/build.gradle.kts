plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "com.eroid.vpn"
    sourceSets.getByName("main").assets.srcDir(rootProject.file("../locales"))
    compileSdk = 35

    defaultConfig {
        applicationId = "com.eroid.vpn"
        minSdk = 24
        targetSdk = 35
        versionCode = 10
        versionName = "1.8.1"

        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk {
            abiFilters.addAll(listOf("arm64-v8a", "armeabi-v7a"))
            if (providers.gradleProperty("armOnly").orNull != "true") {
                abiFilters.addAll(listOf("x86", "x86_64"))
            }
        }
    }

    buildTypes {
        debug { applicationIdSuffix = ".debug" }
        release {
            applicationIdSuffix = ".release"
            isDebuggable = false
            isMinifyEnabled = false
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions {
        jvmTarget = "17"
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging {
        jniLibs {
            useLegacyPackaging = true
        }
    }
}

dependencies {
    testImplementation("junit:junit:4.13.2")
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.ui)
    implementation(libs.androidx.ui.graphics)
    implementation(libs.androidx.ui.tooling.preview)
    implementation(libs.androidx.material3)
    implementation(libs.androidx.material.icons.extended)

    implementation("com.journeyapps:zxing-android-embedded:4.3.0")
    implementation("com.google.zxing:core:3.5.3")
    implementation(libs.okhttp)
    implementation(libs.gson)
    implementation("org.yaml:snakeyaml:2.4")
    implementation(libs.kotlinx.coroutines.android)
    implementation(files("libs/libbox.aar"))
}
