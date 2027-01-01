// The Spring Boot consumer: its sources, the code the seampact plugin generates from `seampact.config.yaml`, and the
// compiler binary pinned by its hash (`-PseampactBinary`).

import java.security.MessageDigest

plugins {
    java
    id("org.springframework.boot") version "4.1.1"
    id("io.github.jubasse.seampact")
}

java {
    toolchain { languageVersion = JavaLanguageVersion.of(providers.gradleProperty("javaVersion").getOrElse("21")) }
}

repositories { mavenCentral() }

dependencies {
    implementation(platform("org.springframework.boot:spring-boot-dependencies:4.1.1"))
    implementation("org.springframework.boot:spring-boot-starter-webmvc")
    implementation("org.springframework.boot:spring-boot-starter-validation")
    implementation("org.springframework.boot:spring-boot-starter-security")
    implementation("io.github.jubasse.seampact:seampact-hooks")
    testImplementation("org.springframework.boot:spring-boot-starter-test")
    testImplementation("org.springframework.boot:spring-boot-starter-webmvc-test")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher")
}

val compilerBinary = file(providers.gradleProperty("seampactBinary").orNull
    ?: error("Pass -PseampactBinary=<path of the seampact compiler binary>."))

seampact {
    binary {
        path = compilerBinary
        sha256 = MessageDigest.getInstance("SHA-256").digest(compilerBinary.readBytes()).joinToString("") { "%02x".format(it) }
    }
}

tasks.test {
    useJUnitPlatform()
}

tasks.bootJar {
    archiveFileName = "consumer.jar"
}

// The springdoc annotations a `nativeDocs` tree imports, on the swagger-core line springdoc 3.2 uses (ADR 0022).
val springdocAnnotations: Configuration by configurations.creating

dependencies { springdocAnnotations("io.swagger.core.v3:swagger-annotations-jakarta:2.2.55") }

// The javac check of static-checks.sh: the generated sources alone, the app's and those of golden-options.yaml, with
// every lint on and no warning allowed. It reads the files as they are on disk and generates nothing.
tasks.register<JavaCompile>("lintGeneratedSources") {
    source(layout.buildDirectory.dir("generated/sources/seampact/main"), layout.buildDirectory.dir("static-checks/generated"))
    include("**/*.java")
    classpath = sourceSets.main.get().compileClasspath + springdocAnnotations
    destinationDirectory = layout.buildDirectory.dir("static-checks/classes")
    options.compilerArgs.addAll(listOf("-Xlint:all", "-Werror"))
    options.isIncremental = false
}
