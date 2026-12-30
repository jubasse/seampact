// seampact-spring-boot (ADR 0022): the Spring Boot server target, a pure generator both build plugins call. Its
// golden test compares its output with the committed tree that seampact-spring-runtime compiles and runs.

import io.github.jubasse.seampact.conventions.WriteVersionConstant
import org.jetbrains.kotlin.gradle.dsl.KotlinVersion

plugins {
    id("seampact.library-module")
    alias(libs.plugins.kotlin.jvm)
}

description = "The seampact Spring Boot code generator that the Gradle and Maven plugins call."

// `-PupdateGolden` rewrites the golden tree from the generator instead of comparing with it.
val updateGolden: Boolean = providers.gradleProperty("updateGolden").isPresent

val repositoryRoot = rootProject.projectDir.parentFile

val generatedCodeDirectory = rootProject.layout.projectDirectory.dir("seampact-spring-runtime/src/generatedCode")

val goldenDirectory = generatedCodeDirectory.dir("generated/java")

// The golden tree of the opt-ins every default leaves off: Spring Security, springdoc, `frameworkDocs: off`.
val optInsGoldenDirectory = generatedCodeDirectory.dir("generated-opt-ins/java")

dependencies {
    api(project(":seampact-ir"))
    implementation(libs.javapoet)
    implementation(libs.kotlinx.serialization.json)

    // Test only: the generator and the runtime of one build carry one version (ADR 0025, G1).
    testImplementation(project(":seampact-spring-runtime"))
    testImplementation(platform(libs.junit.bom))
    testImplementation(libs.junit.jupiter)
    testImplementation(kotlin("test"))
    testRuntimeOnly(libs.junit.platform.launcher)
}

// The version the generated code carries, which the runtime's boot check compares with its own (ADR 0025, G3).
val writeTargetVersion = tasks.register<WriteVersionConstant>("writeTargetVersion") {
    version = project.version.toString()
    className = "io.github.jubasse.seampact.springboot.SpringBootTargetVersion"
    documentation = "The version of the seampact-spring-boot target, which it stamps into the code it generates."
    outputDirectory = layout.buildDirectory.dir("generated/target-version")
}

sourceSets.main {
    java.srcDir(writeTargetVersion)
}

kotlin {
    explicitApi()
    compilerOptions {
        allWarningsAsErrors = true
        // The Gradle plugin loads this module on the Kotlin its lowest supported Gradle embeds (8.14: Kotlin 2.0).
        apiVersion = KotlinVersion.KOTLIN_2_0
        languageVersion = KotlinVersion.KOTLIN_2_0
        freeCompilerArgs.add("-Xsuppress-version-warnings")
    }
}

tasks.test {
    useJUnitPlatform()
    systemProperty("seampact.repositoryRoot", repositoryRoot.absolutePath)
    systemProperty("seampact.goldenDirectory", goldenDirectory.asFile.absolutePath)
    systemProperty("seampact.optInsGoldenDirectory", optInsGoldenDirectory.asFile.absolutePath)
    systemProperty("seampact.updateGolden", updateGolden.toString())
    inputs.dir(repositoryRoot.resolve("fixtures/golden/reference"))
    inputs.dir(repositoryRoot.resolve("fixtures/golden/pack-spring"))
    inputs.dir(repositoryRoot.resolve("fixtures/golden/pack-hal"))
    inputs.dir(repositoryRoot.resolve("fixtures/golden/pack-api-platform"))
    inputs.dir(goldenDirectory)
    inputs.dir(optInsGoldenDirectory)
    // An update run rewrites the golden tree, so it always runs. A local copy: the spec must not capture the script.
    val rewritesGolden = updateGolden
    outputs.cacheIf { !rewritesGolden }
    outputs.upToDateWhen { !rewritesGolden }
}
