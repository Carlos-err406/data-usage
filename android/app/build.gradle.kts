plugins { id("com.android.application") }

android {
    namespace = "org.datausage.android"
    compileSdk = 37
    defaultConfig {
        applicationId = "org.datausage.android"
        minSdk = 36
        targetSdk = 37
        versionCode = 1
        versionName = "1.0"
        testInstrumentationRunner = "android.test.InstrumentationTestRunner"
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    useLibrary("android.test.runner")
    useLibrary("android.test.base")
}

dependencies { testImplementation("junit:junit:4.13.2") }
