package com.tailscale.ipn;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.util.Log;

/** What the Tailscale app takes from other apps, written in the log and done. */
public class IPNReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context contexto, Intent intent) {
        Log.i("TailscaleDeMentira", intent.getAction());
        contexto.startService(new Intent(intent.getAction()).setClass(contexto, IPNService.class));
    }
}
