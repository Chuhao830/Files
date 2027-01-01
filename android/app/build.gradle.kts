plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}
android {
    namespace = "com.chuhao.filesphone"
    compileSdk = 34
    defaultConfig {
        applicationId = "com.chuhao.filesphone"
        minSdk = 26
        targetSdk = 34
        versionCode = 184
        versionName = "1.2.98"
    }
    signingConfigs {
        create("files") {
            storeFile = file("files-phone.jks")
            storePassword = "filesphone"
            keyAlias = "filesphone"
            keyPassword = "filesphone"
        }
    }
    buildTypes {
        debug { signingConfig = signingConfigs.getByName("files") }
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("files")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
}
dependencies {
    implementation("com.google.zxing:core:3.5.3")
}
