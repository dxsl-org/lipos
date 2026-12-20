plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "{{app_id}}"
    compileSdk = 34

    defaultConfig {
        applicationId = "{{app_id}}"
        minSdk = 26
        targetSdk = 34
        versionCode = 1
        versionName = "0.1.0"
    }

    buildFeatures {
        prefab = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }
}

dependencies {
    implementation("androidx.games:games-activity:3.0.5")
    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.activity:activity-ktx:1.9.2")
    implementation("androidx.appcompat:appcompat:1.7.0")
}

val buildRustNdk = tasks.register<Exec>("buildRustNdk") {
    val skip = (findProperty("liposSkipCargoNdk") as String?)?.toBoolean() ?: false
    onlyIf { !skip }
    workingDir = file("../../..")
    val isRelease = gradle.startParameter.taskNames.any { it.contains("Release", ignoreCase = true) }
    val args = mutableListOf(
        "cargo",
        "ndk",
        "-t",
        "arm64-v8a",
        "-t",
        "x86_64",
        "-o",
        file("src/main/jniLibs").absolutePath,
        "build",
    )
    if (isRelease) {
        args.add("--release")
    }
    commandLine(args)
}

tasks.named("preBuild") {
    dependsOn(buildRustNdk)
}
