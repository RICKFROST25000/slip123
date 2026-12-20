package com.example.slipstream.vpn

import android.content.Context
import android.content.Intent
import android.net.VpnService
import android.os.Build

object HevVpnController {
    /** Call from an Activity and launch the returned Intent when it is non-null. */
    fun prepare(context: Context): Intent? = VpnService.prepare(context)

    /** Call only after the Slipstream client is already listening on 127.0.0.1. */
    fun start(
        context: Context,
        localPort: Int = 10808,
        username: String = "",
        password: String = "",
        udpMode: String = "tcp"
    ) {
        val intent = Intent(context, HevVpnService::class.java).apply {
            action = HevVpnService.ACTION_START
            putExtra(HevVpnService.EXTRA_LOCAL_PORT, localPort)
            putExtra(HevVpnService.EXTRA_USERNAME, username)
            putExtra(HevVpnService.EXTRA_PASSWORD, password)
            putExtra(HevVpnService.EXTRA_UDP_MODE, udpMode)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            context.startForegroundService(intent)
        } else {
            context.startService(intent)
        }
    }

    fun stop(context: Context) {
        context.startService(Intent(context, HevVpnService::class.java).apply {
            action = HevVpnService.ACTION_STOP
        })
    }
}
