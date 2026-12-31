import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// La versión vive en android/version.txt; el número interno sale de ella: 1.2.3 → 10203.
val version = rootProject.file("version.txt").readText().trim()
val partes = version.split(".").map { it.toInt() }

android {
    namespace = "com.bernardofunes.lexleo"
    compileSdk = 36
    defaultConfig {
        applicationId = "com.bernardofunes.lexleo"
        minSdk = 30
        targetSdk = 36
        versionCode = partes[0] * 10000 + partes[1] * 100 + partes[2]
        versionName = System.getenv("LEXLEO_VERSION") ?: version
        System.getenv("LEXLEO_VERSION")?.let { v -> v.split(".").map { it.toInt() }.let { versionCode = it[0] * 10000 + it[1] * 100 + it[2] } }
        // Solo la prueba automática cambia esta dirección, para no depender de una versión ya publicada.
        val lista = System.getenv("LEXLEO_LISTA")
        buildConfigField("String", "LISTA", "\"${lista ?: "https://api.github.com/repos/ultramilcar/Lexleo/releases?per_page=30"}\"")
        manifestPlaceholders["sinCifrar"] = (lista != null).toString()
        ndk { abiFilters += (System.getenv("LEXLEO_ABI") ?: "arm64-v8a").split(",") }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "reglas.pro")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    // Las letras son las mismas de la versión para Windows.
    sourceSets["main"].assets.srcDirs("src/main/assets", "../../recursos/letras")
    androidResources { localeFilters += listOf("es", "en") }
    packaging {
        jniLibs.useLegacyPackaging = false
        resources.excludes += setOf("META-INF/*.version", "META-INF/**/LICENSE*", "kotlin/**", "DebugProbesKt.bin", "*.properties")
    }
    lint {
        checkReleaseBuilds = true
        abortOnError = true
        warningsAsErrors = false
        disable += setOf("AndroidGradlePluginVersion", "GradleDependency", "NewerVersionAvailable", "ScopedStorage", "QueryAllPackagesPermission", "RequestInstallPackagesPolicy", "ChromeOsAbiSupport", "OldTargetApi", "AllFilesAccessPolicy")
    }
}

kotlin { compilerOptions { jvmTarget.set(JvmTarget.JVM_17) } }

dependencies {
    val compose = platform("androidx.compose:compose-bom:2025.12.00")
    implementation(compose)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.12.2")
    implementation("androidx.core:core-ktx:1.17.0")
    implementation("androidx.core:core-splashscreen:1.2.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.10.0")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.10.0")
    val camara = "1.5.2"
    implementation("androidx.camera:camera-camera2:$camara")
    implementation("androidx.camera:camera-lifecycle:$camara")
    implementation("androidx.camera:camera-view:$camara")
}
