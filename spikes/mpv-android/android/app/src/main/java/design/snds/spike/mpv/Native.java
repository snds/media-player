package design.snds.spike.mpv;

/** JNI into harness/android/probe_jni.c. Loading it pulls in libmpv and the shared FFmpeg libraries. */
final class Native {
    static { System.loadLibrary("mpvprobe"); }
    static native int probe(String file, String outPrefix, String mode, String sid, String stdoutPath);
    static native String licences();
    static native String decoders();
    static native String mapped();
    private Native() {}
}
