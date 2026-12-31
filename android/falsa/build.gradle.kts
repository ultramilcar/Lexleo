// Imitación mínima de Firma365, solo para comprobar en el teléfono virtual la ida y vuelta del documento.
plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}
android {
    namespace = "com.bit4id.bcr"
    compileSdk = 36
    defaultConfig {
        applicationId = "com.bit4id.bcr"
        minSdk = 30
        targetSdk = 36
        versionCode = 1
        versionName = "0"
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }
