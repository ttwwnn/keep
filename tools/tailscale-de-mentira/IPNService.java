package com.tailscale.ipn;

import android.content.Intent;
import android.net.VpnService;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;

/**
 * A VPN with an address of Tailscale's that carries nothing. It takes its time to come up and to go down (the
 * properties debug.keep.sobe_ms and debug.keep.desce_ms), and asked to come up while it is still up it does nothing,
 * also when it was just asked to go down: the worst order for an app closed and opened again at once.
 */
public class IPNService extends VpnService {
    private final Handler manejo = new Handler(Looper.getMainLooper());
    private ParcelFileDescriptor tunel;

    @Override
    public int onStartCommand(Intent intent, int flags, int id) {
        if (intent == null) return START_NOT_STICKY;
        if (!intent.getAction().equals("com.tailscale.ipn.CONNECT_VPN")) manejo.postDelayed(this::desce, atraso("desce"));
        else if (tunel == null) manejo.postDelayed(this::sobe, atraso("sobe"));
        return START_NOT_STICKY;
    }

    private void sobe() {
        // Allowed beforehand (appops ACTIVATE_VPN), as the person allows the real one once: prepare takes it.
        if (tunel != null || prepare(this) != null) return;
        tunel = new Builder().addAddress("100.64.7.7", 32).addRoute("100.64.0.0", 10).establish();
    }

    private void desce() {
        try {
            if (tunel != null) tunel.close();
        } catch (IOException e) {
            throw new RuntimeException(e);
        }
        tunel = null;
    }

    private static long atraso(String qual) {
        try {
            Process p = new ProcessBuilder("getprop", "debug.keep." + qual + "_ms").start();
            return Long.parseLong(new BufferedReader(new InputStreamReader(p.getInputStream())).readLine().trim());
        } catch (IOException | NumberFormatException e) {
            return 1000;
        }
    }
}
