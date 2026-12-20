# Add project specific ProGuard rules here.
# You can control the set of applied configuration files using the
# proguardFiles setting in build.gradle.
#
# For more details, see
#   http://developer.android.com/guide/developing/tools/proguard.html

# If your project uses WebView with JS, uncomment the following
# and specify the fully qualified class name to the JavaScript interface
# class:
#-keepclassmembers class fqcn.of.javascript.interface.for.webview {
#   public *;
#}

# Uncomment this to preserve the line number information for
# debugging stack traces.
#-keepattributes SourceFile,LineNumberTable

# If you keep the line number information, uncomment this to
# hide the original source file name.
#-renamesourcefileattribute SourceFile

# The assistant's way in and out of Rust (src-tauri/src/assistente.rs): its native method, the Keystore's static methods
# Rust calls, and the listener's, all by their names.
-keep class br.ttwwnn.keep.AssistenteNativo { *; }
-keep interface br.ttwwnn.keep.AssistenteNativo$Ouvinte { *; }
-keepclassmembers class * implements br.ttwwnn.keep.AssistenteNativo$Ouvinte { *; }
