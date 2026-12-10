// An image of the phone's into Android's clipboard, as an app that copies one puts it there: its address in the media
// store, lent to whoever pastes it. For tools/android-e2e.mjs ("anexar pela barra"), run by adb as the shell user:
//
//   CLASSPATH=<dex> app_process / CopiaImagem content://media/external/images/media/<id>
//
// Through the clipboard's own service, as the shell (scrcpy does the same): ClipboardManager wants an app's context.

import android.content.ClipData;
import android.net.Uri;
import android.os.IBinder;
import java.lang.reflect.Method;

public class CopiaImagem {
    public static void main(String[] args) throws Exception {
        ClipData clip = new ClipData("imagem", new String[] {"image/png"}, new ClipData.Item(Uri.parse(args[0])));
        IBinder servico = (IBinder) Class.forName("android.os.ServiceManager").getMethod("getService", String.class)
            .invoke(null, "clipboard");
        Object clipboard = Class.forName("android.content.IClipboard$Stub").getMethod("asInterface", IBinder.class)
            .invoke(null, servico);
        for (Method m : clipboard.getClass().getMethods()) {
            if (!m.getName().equals("setPrimaryClip")) continue;
            // (clip, callingPackage[, attributionTag], userId[, deviceId]), as the Android version has it.
            Class<?>[] tipos = m.getParameterTypes();
            Object[] valores = new Object[tipos.length];
            valores[0] = clip;
            valores[1] = "com.android.shell";
            for (int i = 2; i < tipos.length; i++) valores[i] = tipos[i] == String.class ? null : (Object) 0;
            m.invoke(clipboard, valores);
            System.out.println("copiada");
            return;
        }
        throw new IllegalStateException("o serviço da área de transferência não tem setPrimaryClip");
    }
}
