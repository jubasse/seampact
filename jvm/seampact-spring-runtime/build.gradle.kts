// seampact-spring-runtime (ADR 0025): the boundary runtime the Spring Boot target's generated code imports, the
// package `io.github.jubasse.seampact.springboot.runtime`. Every Spring module is provided by the app's own Spring
// Boot, so the published POM names none; Spring Data and Spring Security are named only by `SpringDataPages` and
// `SecurityRefusals`, which load only in an app that uses them.

import io.github.jubasse.seampact.conventions.WriteVersionConstant
import org.gradle.api.publish.maven.tasks.GenerateMavenPom

plugins {
    id("seampact.library-module")
    `java-library`
}

// `-PtestJdk=<major>` also compiles the generated code on that JDK (the convention plugin runs the tests on it).
val testJdk: String? = providers.gradleProperty("testJdk").orNull

val repositoryRoot = rootProject.projectDir.parentFile

description = "The boundary runtime that the Spring Boot code seampact generates imports."

dependencies {
    api(project(":seampact-hooks"))

    // Provided: the versions come from the app's Spring Boot line, so adding seampact never moves it.
    compileOnly(platform(libs.spring.boot.dependencies))
    compileOnly(libs.spring.boot.starter.webmvc)
    compileOnly("org.springframework.data:spring-data-commons")
    compileOnly(libs.spring.boot.starter.security)

    testImplementation(platform(libs.spring.boot.dependencies))
    testImplementation(libs.spring.boot.starter.webmvc)
    testImplementation(libs.spring.boot.starter.security)
    testImplementation(libs.spring.test)
    testImplementation(platform(libs.junit.bom))
    testImplementation(libs.junit.jupiter)
    testRuntimeOnly(libs.junit.platform.launcher)
}

// The runtime's version constant, read by the generate-time check and the boot check (ADR 0025, G2 and G3).
val writeRuntimeVersion = tasks.register<WriteVersionConstant>("writeRuntimeVersion") {
    version = project.version.toString()
    className = "io.github.jubasse.seampact.springboot.runtime.SeampactRuntimeVersion"
    documentation = "The version of seampact-spring-runtime, which the generated code's version is checked against."
    outputDirectory = layout.buildDirectory.dir("generated/runtime-version")
}

sourceSets.main {
    java.srcDir(writeRuntimeVersion)
}

tasks.withType<JavaCompile>().configureEach {
    options.compilerArgs.addAll(listOf("-Xlint:all", "-Werror"))
}

tasks.test {
    useJUnitPlatform()
    systemProperty("seampact.repositoryRoot", repositoryRoot.absolutePath)
    // The vectors are shared with the Node, PHP and Python runtimes; declared so a change reruns the test.
    inputs.dir(repositoryRoot.resolve("fixtures/vectors"))
}

// The generated code as an app compiles it: the Spring Boot 4 starters it needs, this runtime, and the checks that
// run the compiled tree: its records' redaction and the boundary runtime on mock requests.
val generatedCode: SourceSet = sourceSets.create("generatedCode") {
    java.srcDir("src/generatedCode/generated/java")
    java.srcDir("src/generatedCode/generated-opt-ins/java")
    // The opt-ins tree's `frameworkDocs: off` file, which a check hands to springdoc.
    resources.srcDir("src/generatedCode/generated-opt-ins/java")
    resources.include("*.properties")
}

dependencies {
    "generatedCodeImplementation"(platform(libs.spring.boot.dependencies))
    "generatedCodeImplementation"(libs.spring.boot.starter.webmvc)
    "generatedCodeImplementation"(libs.spring.boot.starter.validation)
    "generatedCodeImplementation"(libs.spring.boot.starter.security)
    "generatedCodeImplementation"(libs.swagger.annotations.jakarta)
    "generatedCodeImplementation"(libs.springdoc.webmvc.api)
    "generatedCodeImplementation"(project(path))
    "generatedCodeImplementation"(libs.spring.test)
    "generatedCodeImplementation"(platform(libs.junit.bom))
    "generatedCodeImplementation"(libs.junit.jupiter)
    "generatedCodeRuntimeOnly"(libs.junit.platform.launcher)
}

tasks.named<JavaCompile>(generatedCode.compileJavaTaskName) {
    if (testJdk != null) {
        javaCompiler = javaToolchains.compilerFor {
            languageVersion = JavaLanguageVersion.of(testJdk)
        }
    }
}

val generatedCodeTest = tasks.register<Test>("generatedCodeTest") {
    description = "Compiles the generated code against Spring Boot 4 on the test JDK and checks its redaction."
    group = LifecycleBasePlugin.VERIFICATION_GROUP
    testClassesDirs = generatedCode.output.classesDirs
    classpath = generatedCode.runtimeClasspath
    useJUnitPlatform()
    shouldRunAfter(tasks.test)
}

// The published POM names no Spring module: the app's Spring Boot provides them, so adding seampact never moves the
// app's Spring Boot version.
val generatePublishedPom = tasks.named<GenerateMavenPom>("generatePomFileForMavenPublication")
val checkPublishedPom = tasks.register("checkPublishedPom") {
    description = "Checks that the published POM of seampact-spring-runtime depends on no Spring module."
    inputs.files(generatePublishedPom)
    val publishedPom = generatePublishedPom.map { it.destination }

    doLast {
        val springGroups = Regex("<groupId>(org\\.springframework[^<]*)</groupId>").findAll(publishedPom.get().readText()).map { it.groupValues[1] }.toList()
        check(springGroups.isEmpty()) {
            "the published POM of seampact-spring-runtime depends on $springGroups; fix: declare every Spring module compileOnly, the app's Spring Boot provides it."
        }
    }
}

tasks.check {
    dependsOn(checkPublishedPom)
    dependsOn(generatedCodeTest)
}
