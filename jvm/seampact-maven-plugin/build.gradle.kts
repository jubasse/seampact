// seampact-maven-plugin (ADR 0010, ADR 0011): the Maven plugin `io.github.jubasse:seampact-maven-plugin`. Its goals
// `generate` and `check` run the pinned seampact binary on `seampact.config.yaml` or the plugin's `<configuration>`,
// and `generate` adds the spring-boot roots to the compile sources. Built here with Gradle (ADR 0010), so `jvm/` keeps
// one build tool.

import io.github.jubasse.seampact.conventions.PublishedModulePlugin

plugins {
    id("seampact.library-module")
    alias(libs.plugins.kotlin.jvm)
    alias(libs.plugins.maven.plugin.development)
}

description = "Seampact for Spring Boot: generates the Java code of a YAML API contract when you build, with request and reply checks around your controllers."

// `-PtestMaven=<version>` runs the Maven builds of the tests on that Maven release (CI passes 3.9 and 4); without it
// they run on the 3.9 floor.
val testMaven: String = providers.gradleProperty("testMaven").getOrElse(libs.versions.apache.maven.get())

// The SHA-256 of each Maven distribution the tests run, which `mvnw` checks before it unpacks it.
val mavenDistributionSha256 = mapOf(
    "3.9.16" to "5af3b743dd8b876b5c45da33b676251e5f1687712644abb4ee519ca56e1d89ce",
    "4.0.0-rc-7" to "6ef648cbd5d06c4669fb43256b2fd03954019d97ab4f42fdfaa0a2d46ede9f2e",
)
val testMavenSha256: String = mavenDistributionSha256[testMaven]
    ?: throw GradleException("No SHA-256 is pinned for Maven $testMaven; add its distribution's hash to mavenDistributionSha256.")

val repositoryRoot = rootProject.projectDir.parentFile

dependencies {
    implementation(project(":seampact-runner"))
    implementation(libs.kotlinx.serialization.json)

    // Provided by Maven at run time.
    compileOnly(libs.maven.plugin.api)
    compileOnly(libs.maven.core)
    compileOnly(libs.maven.plugin.annotations)
    compileOnly(libs.javax.inject)

    testImplementation(libs.maven.core)
    testImplementation(platform(libs.junit.bom))
    testImplementation(libs.junit.jupiter)
    testImplementation(kotlin("test"))
    testImplementation(testFixtures(project(":seampact-runner")))
    testRuntimeOnly(libs.junit.platform.launcher)
}

// The app config's schema of `@seampact/spec`, which types the XML of `<configuration>`, so the schema keeps one source.
val copyAppSchema = tasks.register<Sync>("copyAppSchema") {
    from(repositoryRoot.resolve("packages/core/spec/schemas/config/app.schema.json")) {
        into("io/github/jubasse/seampact/maven")
    }
    into(layout.buildDirectory.dir("generated/app-schema"))
}

sourceSets.main {
    resources.srcDir(copyAppSchema)
}

mavenPlugin {
    goalPrefix = "seampact"
}

// The mojos are Kotlin: the descriptor is read from the Kotlin classes too, not only the Java ones.
tasks.generateMavenPluginDescriptor {
    classesDirs.from(tasks.compileKotlin.flatMap { it.destinationDirectory })
}

kotlin {
    explicitApi()
    compilerOptions {
        allWarningsAsErrors = true
    }
}

// The modules a test's Maven build resolves, published to the root build's file repository.
val publishedModules = listOf(":seampact-ir", ":seampact-hooks", ":seampact-spring-runtime", ":seampact-spring-boot", ":seampact-runner", ":seampact-maven-plugin")

tasks.test {
    useJUnitPlatform()
    dependsOn(publishedModules.map { "$it:publishAllPublicationsToTestRepository" })
    systemProperty("seampact.repositoryRoot", repositoryRoot.absolutePath)
    systemProperty("seampact.testRepository", rootProject.layout.buildDirectory.dir("test-repository").get().asFile.absolutePath)
    systemProperty("seampact.testWorkDirectory", layout.buildDirectory.dir("maven-test").get().asFile.absolutePath)
    systemProperty("seampact.pluginVersion", project.version.toString())
    systemProperty("seampact.springBootVersion", libs.versions.spring.boot.get())
    systemProperty("seampact.testMaven", testMaven)
    systemProperty("seampact.testMavenSha256", testMavenSha256)
    inputs.property("testMaven", testMaven)
    inputs.dir(repositoryRoot.resolve("scripts/consumers/targets/spring-boot/maven"))
    PublishedModulePlugin.declareTestRepositoryInputs(this, publishedModules)
    // The bundle a test publishes to its own repository.
    inputs.file(repositoryRoot.resolve("packages/core/spec/vectors/bundle/vectors.json"))
    // The Maven builds the tests start inherit the environment, MAVEN_ARGS included.
    inputs.property("mavenArgs", providers.environmentVariable("MAVEN_ARGS").orElse(""))
}
