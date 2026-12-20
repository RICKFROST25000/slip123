package com.example.slipstream.vpn

import android.content.Context
import java.io.File

/** Values passed by the existing Slipstream screen after the client listener is ready. */
data class HevVpnConfig(
    val localSocksPort: Int = 10808,
    val username: String = "",
    val password: String = "",
    /** Use "tcp" to carry UDP through a TCP-only Slipstream path. */
    val udpMode: String = "tcp"
)

object HevConfigWriter {
    fun write(context: Context, config: HevVpnConfig): File {
        require(config.localSocksPort in 1..65535) { "Invalid local SOCKS5 port" }
        require(config.udpMode == "tcp" || config.udpMode == "udp") {
            "HEV UDP mode must be 'tcp' or 'udp'"
        }
        require(!config.username.contains('\n') && !config.password.contains('\n')) {
            "SOCKS5 credentials must not contain line breaks"
        }
        require(config.username.isEmpty() || config.password.isNotEmpty()) {
            "A SOCKS5 password is required when a username is supplied"
        }

        val yaml = buildString {
            appendLine("tunnel:")
            appendLine("  name: tun0")
            appendLine("  mtu: 1500")
            appendLine("  ipv4: 198.18.0.1")
            appendLine("  ipv6: 'fc00::1'")
            appendLine("  icmp: 'off'")
            appendLine()
            appendLine("socks5:")
            appendLine("  address: '127.0.0.1'")
            appendLine("  port: ${config.localSocksPort}")
            appendLine("  udp: '${config.udpMode}'")
            if (config.username.isNotEmpty()) {
                appendLine("  username: ${yamlQuote(config.username)}")
                appendLine("  password: ${yamlQuote(config.password)}")
            }
            appendLine()
            appendLine("misc:")
            appendLine("  log-level: warn")
        }

        val directory = File(context.filesDir, "hev").apply {
            check(exists() || mkdirs()) { "Could not create HEV config directory" }
        }
        val file = File(directory, "hev-socks5-tunnel.yaml")
        file.writeText(yaml, Charsets.UTF_8)
        file.setReadable(false, false)
        file.setWritable(false, false)
        file.setReadable(true, true)
        file.setWritable(true, true)
        return file
    }

    private fun yamlQuote(value: String): String = "'${value.replace("'", "''")}'"
}
