package hev.htproxy;

/**
 * JNI contract used by the official HEV Android build.
 * Keep this package and class name unchanged unless HEV is rebuilt with
 * different PKGNAME / CLSNAME compiler definitions.
 */
public final class TProxyService {
    private TProxyService() {}

    public static native boolean TProxyStartService(String configPath, int tunFd);
    public static native boolean TProxyStopService();
    public static native boolean TProxyIsRunning();
    public static native long[] TProxyGetStats();

    static {
        System.loadLibrary("hev-socks5-tunnel");
    }
}
