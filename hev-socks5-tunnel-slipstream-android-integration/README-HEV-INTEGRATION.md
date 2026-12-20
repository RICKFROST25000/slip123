# HEV SOCKS5 Tunnel integration add-on for Slipstream Android

This is an additive integration kit. It does not replace the existing Slipstream Rust source or the working `.github/workflows/android.yml` file.

## What this adds

- A separate GitHub Actions workflow that builds the official HEV 2.21.0 Android shared library for `arm64-v8a` and `armeabi-v7a`.
- A JNI bridge using HEV's default `hev.htproxy.TProxyService` contract.
- Kotlin configuration, VPN service and start/stop controller templates.
- A small Jetpack Compose control panel that can be placed on the existing screen.
- A manifest merge snippet.

## Network layout

```text
Other Android apps
        |
        v
Android VpnService TUN
        |
        v
HEV SOCKS5 Tunnel (tun2socks)
        |
        | SOCKS5 connection to 127.0.0.1:10808
        v
Slipstream client local TCP listener
        |
        v
Slipstream DNS tunnel
        |
        v
Slipstream server --target-address <remote-SOCKS5-host:port>
        |
        v
Remote SOCKS5 service
```

Slipstream remains the DNS transport. HEV is the packet-to-SOCKS5 engine and does not replace Slipstream.

## 1. Add the HEV build workflow

Copy `.github/workflows/hev-android.yml` into the same path in your existing GitHub repository. It is a separate workflow and will not overwrite or modify the working Slipstream workflow.

Open GitHub Actions, select **Build HEV Android native library**, then run it. After it succeeds, download the `hev-socks5-tunnel-jniLibs` artifact. The workflow also includes the upstream HEV license file when it is present in the pinned source checkout.

Copy the resulting library files into the Android app module:

```text
app/src/main/jniLibs/arm64-v8a/libhev-socks5-tunnel.so
app/src/main/jniLibs/armeabi-v7a/libhev-socks5-tunnel.so
```

Keep the existing Slipstream executable files in those same ABI folders. Do not rename HEV's `.so`: it is a real shared library loaded through JNI. The current Slipstream client/server files are executable binaries packaged with `.so` suffixes and launched as processes; those are different kinds of native files.

The workflow pins the official HEV release tag `2.21.0`, not the moving `main` branch or the daily snapshot. The release includes Android build targets and the JNI-facing library.

## 2. Add the JNI class

Copy `android-integration/hev/TProxyService.java` to:

```text
app/src/main/java/hev/htproxy/TProxyService.java
```

Keep `hev.htproxy.TProxyService` unchanged. The workflow builds HEV with its default JNI package/class contract. The class exposes start, stop, running-state and traffic-statistics methods.

## 3. Add the Kotlin files

Copy these files into the app source tree, changing the placeholder package `com.example.slipstream` to the app's actual namespace:

- `HevConfigWriter.kt`
- `HevVpnService.kt`
- `HevVpnController.kt`
- `HevVpnControls.kt`

`HevVpnControls` uses Jetpack Compose Material 3. The service/controller code uses Android framework APIs and the `TProxyService` JNI bridge.

The service expects the existing Slipstream client to be running already and listening on loopback. The default local port in the sample is `10808`; change it to the TCP listen port already used in your app.

The app's existing Slipstream client arguments should include:

```text
--tcp-listen-host 127.0.0.1
--tcp-listen-port 10808
--domain YOUR_TUNNEL_DOMAIN
--resolver YOUR_DNS_RESOLVER:53
```

Use `--authoritative` instead of `--resolver` when the selected endpoint is an authoritative resolver. This is the actual CLI option naming in the supplied Slipstream source.

On the remote Slipstream server, `--target-address` must point to the remote SOCKS5 service. The local Slipstream listener is a raw TCP forwarder that carries the SOCKS5 handshake bytes; it is not itself a SOCKS5 server implementation.

## 4. Merge the manifest entries

Merge `android-integration/manifest/AndroidManifest-additions.xml` into the existing app manifest. Do not replace the existing manifest. Keep the VPN service protected by `android.permission.BIND_VPN_SERVICE`.

The manifest snippet declares `systemExempted` for Android 14+ because Android documents configured VPN applications as an eligible use case. The service establishes the VPN interface before promoting itself to the foreground. Review the app's target SDK and Play Console foreground-service declaration before publishing.

The Activity must call `VpnService.prepare(context)` and show the Android system consent screen whenever the returned Intent is non-null. Only after the user grants access should it call `HevVpnController.start(...)`.

## 5. Connect sequence in the existing UI

1. Start the existing Slipstream client process using the user's saved domain/resolver/certificate settings.
2. Ensure its local TCP listener is `127.0.0.1:10808` (or pass the port actually used by the app).
3. Request Android VPN permission with `HevVpnController.prepare(activity)`.
4. After permission is granted, call `HevVpnController.start(context, localPort = 10808, ...)`.
5. On disconnect, call `HevVpnController.stop(context)` first, then stop the existing Slipstream client process.

Add `HevVpnControls(...)` to the existing Compose screen and connect its callbacks to this sequence. The control panel accepts status from the app's existing state holder; it does not create a second UI shell.

## Important UDP requirement

The sample selects HEV's `udp: 'tcp'` mode so UDP datagrams can be carried as TCP streams over the Slipstream path. This mode requires the remote SOCKS5 service to support HEV-compatible UDP-over-TCP relay. The HEV project's own SOCKS5 server supports that extension. A generic SOCKS5 server that only offers ordinary UDP ASSOCIATE will not automatically provide end-to-end UDP through Slipstream, because Slipstream carries TCP streams, not arbitrary UDP datagrams.

Until the remote server is confirmed to support UDP-over-TCP, treat this as a TCP-focused tunnel and do not claim that all UDP applications are tunneled. DNS and apps that rely heavily on UDP need explicit testing against the chosen server.

## Routing and loop prevention

The sample excludes the Slipstream app's own package from the VPN routes. This keeps the app's DNS transport and the local HEV-to-Slipstream connection outside the TUN, preventing them from being routed back into themselves. Other installed apps are routed through the VPN. The Slipstream control app itself is therefore not tunneled by this starter configuration.

## Important integration boundary

The supplied `slipstream-rust-main-patched-picoquic-local-changes-fix.zip` contains the Rust client/server and native build workflow, but it does not contain the Android app's `app/src/main`, Kotlin UI, Gradle module or AndroidManifest files. Consequently, this add-on prepares the native library pipeline and Android integration templates, but it cannot safely merge them into the exact existing screen or verify the final APK yet.

To produce a single fully merged app project, the Android Studio/AI Studio source export is still needed. It should include the app module's Gradle files, `AndroidManifest.xml`, Kotlin/Java source, and current `jniLibs` or native packaging configuration. The current working Slipstream workflow should be retained when that merge is performed.
