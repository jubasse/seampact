package io.github.jubasse.seampact.runner.binary

import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.file.Files
import java.nio.file.Path

/**
 * The platform an executable is built for, read from its ELF, Mach-O or PE header and named as [HostPlatform.name], so
 * a binary of another platform is refused by name before it starts. A format or a machine it does not know gives
 * null: the system judges that file.
 */
internal object BinaryFormat {
    private const val HEADER_BYTES = 4096

    private const val ELF_MAGIC = 0x464c457f
    private const val ELF_MACHINE_OFFSET = 18
    private val ELF_MACHINES = mapOf(0x3e to BinaryPlatform.LINUX_X64.hostName, 0xb7 to BinaryPlatform.LINUX_ARM64.hostName)

    private const val MACH_O_64_MAGIC = 0xfeedfacf.toInt()
    private const val MACH_O_CPU_OFFSET = 4
    private val MACH_O_CPUS = mapOf(0x01000007 to BinaryPlatform.DARWIN_X64.hostName, 0x0100000c to BinaryPlatform.DARWIN_ARM64.hostName)

    private const val DOS_MAGIC = 0x5a4d
    private const val PE_OFFSET_OFFSET = 0x3c
    private const val PE_MAGIC = 0x00004550
    private const val PE_MACHINE_OFFSET = 4
    private val PE_MACHINES = mapOf(0x8664 to BinaryPlatform.WIN32_X64.hostName, 0xaa64 to "Windows aarch64")

    fun platformOf(file: Path): String? = platformOf(Files.newInputStream(file).use { it.readNBytes(HEADER_BYTES) })

    fun platformOf(headerBytes: ByteArray): String? {
        val header = ByteBuffer.wrap(headerBytes).order(ByteOrder.LITTLE_ENDIAN)
        val magic = header.intAt(0)

        return when {
            magic == ELF_MAGIC -> ELF_MACHINES[header.shortAt(ELF_MACHINE_OFFSET)]
            magic == MACH_O_64_MAGIC -> MACH_O_CPUS[header.intAt(MACH_O_CPU_OFFSET)]
            header.shortAt(0) == DOS_MAGIC -> windowsPlatform(header)
            else -> null
        }
    }

    private fun windowsPlatform(header: ByteBuffer): String? {
        val peOffset = header.intAt(PE_OFFSET_OFFSET) ?: return null
        if (header.intAt(peOffset) != PE_MAGIC) return null

        return PE_MACHINES[header.shortAt(peOffset + PE_MACHINE_OFFSET)]
    }

    private fun ByteBuffer.intAt(offset: Int): Int? = if (holds(offset, Int.SIZE_BYTES)) getInt(offset) else null

    private fun ByteBuffer.shortAt(offset: Int): Int? =
        if (holds(offset, Short.SIZE_BYTES)) getShort(offset).toUShort().toInt() else null

    private fun ByteBuffer.holds(offset: Int, size: Int): Boolean = offset >= 0 && offset <= limit() - size
}
