package io.github.jubasse.seampact.runner.binary

/**
 * The host as the JVM reports it, `os.name` and `os.arch`. [name] is its system and machine under one spelling each,
 * the one [BinaryPlatform.hostName] and [BinaryFormat] use. The C library is not told apart: the Linux binaries are
 * static, so one runs on glibc and musl alike.
 */
public data class HostPlatform(val osName: String, val osArch: String) {
    public val name: String get() = "${systemOf(osName)} ${MACHINES[osArch] ?: osArch}"

    public companion object {
        private const val WINDOWS = "Windows"
        private val MACHINES = mapOf("amd64" to "x86_64", "arm64" to "aarch64")

        /** The running JVM's host. */
        public fun current(): HostPlatform = HostPlatform(System.getProperty("os.name"), System.getProperty("os.arch"))

        // `os.name` holds the Windows release (`Windows 11`).
        private fun systemOf(osName: String): String = if (osName.startsWith(WINDOWS)) WINDOWS else osName
    }
}
