package com.cuongbro.nrochill;

import android.app.Activity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.graphics.Color;
import android.graphics.Insets;
import android.os.Build;
import android.os.Bundle;
import android.text.InputType;
import android.util.Log;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowManager.LayoutParams;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.view.inputmethod.SurroundingText;
import android.widget.FrameLayout;

import quad_native.QuadNative;

class QuadSurface
    extends SurfaceView
    implements
        View.OnTouchListener,
        View.OnKeyListener,
        SurfaceHolder.Callback {

    // Private-use sentinel consumed in exact FIFO order by the Rust client's
    // get_char_pressed() loop so multi-character IME replacements (e.g. Vietnamese
    // Telex/VNI composing diffs and deleteSurroundingText) never lose ordering or count.
    static final int IME_BACKSPACE_CODEPOINT = 0xE008;
    private static final int MAX_SHADOW_CHARS = 128;

    private final Object imeLock = new Object();
    private final StringBuilder composingText = new StringBuilder();
    private final StringBuilder shadowText = new StringBuilder();
    private int lastDownKeyCode = 0;
    private boolean lastDownEmittedChar = false;
    private boolean backspaceKeyDown = false;

    public QuadSurface(Context context) {
        super(context);
        getHolder().addCallback(this);

        setFocusable(true);
        setFocusableInTouchMode(true);
        requestFocus();
        setOnTouchListener(this);
        setOnKeyListener(this);
    }

    public void resetComposing() {
        synchronized (imeLock) {
            composingText.setLength(0);
            shadowText.setLength(0);
            backspaceKeyDown = false;
        }
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        Log.i("SAPP", "surfaceCreated");
        Surface surface = holder.getSurface();
        QuadNative.surfaceOnSurfaceCreated(surface);
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        Log.i("SAPP", "surfaceDestroyed");
        Surface surface = holder.getSurface();
        QuadNative.surfaceOnSurfaceDestroyed(surface);
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        Log.i("SAPP", "surfaceChanged");
        Surface surface = holder.getSurface();
        QuadNative.surfaceOnSurfaceChanged(surface, width, height);
    }

    @Override
    public boolean onTouch(View v, MotionEvent event) {
        int pointerCount = event.getPointerCount();
        int action = event.getActionMasked();

        switch (action) {
        case MotionEvent.ACTION_MOVE: {
            for (int i = 0; i < pointerCount; i++) {
                final int id = event.getPointerId(i);
                final float x = event.getX(i);
                final float y = event.getY(i);
                QuadNative.surfaceOnTouch(id, 0, x, y);
            }
            break;
        }
        case MotionEvent.ACTION_UP: {
            final int id = event.getPointerId(0);
            final float x = event.getX(0);
            final float y = event.getY(0);
            QuadNative.surfaceOnTouch(id, 1, x, y);
            break;
        }
        case MotionEvent.ACTION_DOWN: {
            final int id = event.getPointerId(0);
            final float x = event.getX(0);
            final float y = event.getY(0);
            QuadNative.surfaceOnTouch(id, 2, x, y);
            break;
        }
        case MotionEvent.ACTION_POINTER_UP: {
            final int pointerIndex = event.getActionIndex();
            final int id = event.getPointerId(pointerIndex);
            final float x = event.getX(pointerIndex);
            final float y = event.getY(pointerIndex);
            QuadNative.surfaceOnTouch(id, 1, x, y);
            break;
        }
        case MotionEvent.ACTION_POINTER_DOWN: {
            final int pointerIndex = event.getActionIndex();
            final int id = event.getPointerId(pointerIndex);
            final float x = event.getX(pointerIndex);
            final float y = event.getY(pointerIndex);
            QuadNative.surfaceOnTouch(id, 2, x, y);
            break;
        }
        case MotionEvent.ACTION_CANCEL: {
            for (int i = 0; i < pointerCount; i++) {
                final int id = event.getPointerId(i);
                final float x = event.getX(i);
                final float y = event.getY(i);
                QuadNative.surfaceOnTouch(id, 3, x, y);
            }
            break;
        }
        default:
            break;
        }

        return true;
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return true;
    }

    @Override
    public boolean onKeyPreIme(int keyCode, KeyEvent event) {
        if (keyCode == KeyEvent.KEYCODE_BACK && getContext() instanceof MainActivity) {
            MainActivity activity = (MainActivity) getContext();
            if (activity.wantsKeyboard()) {
                if (event.getAction() == KeyEvent.ACTION_UP && !event.isCanceled()) {
                    activity.hideKeyboardFromBack();
                }
                return true;
            }
        }
        return super.onKeyPreIme(keyCode, event);
    }

    private static native int nativeImeMode();

    @Override
    public InputConnection onCreateInputConnection(EditorInfo outAttrs) {
        int mode = nativeImeMode();
        outAttrs.inputType = mode == 1
            ? InputType.TYPE_CLASS_NUMBER
            : mode == 2
                ? InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD
                : InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_ACTION_DONE;
        if (mode == 2 && Build.VERSION.SDK_INT >= 26) {
            outAttrs.imeOptions |= EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING;
        }
        resetComposing();
        // The game owns the actual cursor. Give IMEs a local cursor context
        // after restartInput so a first short backspace is still sent to us.
        String before = getShadowBeforeCursor(128);
        outAttrs.initialSelStart = before.length();
        outAttrs.initialSelEnd = before.length();
        if (Build.VERSION.SDK_INT >= 30 && mode != 2) {
            outAttrs.setInitialSurroundingText(before);
        }
        return Build.VERSION.SDK_INT >= 31
            ? new SurroundingInputConnection(this)
            : new QuadInputConnection(this);
    }

    @Override
    public boolean onKey(View v, int keyCode, KeyEvent event) {
        return handleKeyEvent(event);
    }

    boolean handleKeyEvent(KeyEvent event) {
        if (event == null) {
            return false;
        }
        final int keyCode = event.getKeyCode();
        final int action = event.getAction();

        // Allow system navigation / volume hardware keys to behave normally.
        if (keyCode == KeyEvent.KEYCODE_BACK
            || keyCode == KeyEvent.KEYCODE_VOLUME_UP
            || keyCode == KeyEvent.KEYCODE_VOLUME_DOWN
            || keyCode == KeyEvent.KEYCODE_VOLUME_MUTE) {
            return false;
        }

        if (action == KeyEvent.ACTION_MULTIPLE) {
            if (keyCode == KeyEvent.KEYCODE_DEL) {
                int count = Math.max(1, event.getRepeatCount());
                onImeDeleteSurrounding(count, true);
                return true;
            }
            @SuppressWarnings("deprecation")
            String chars = event.getCharacters();
            if (chars != null && !chars.isEmpty()) {
                synchronized (imeLock) {
                    composingText.setLength(0);
                    emitUnicodeString(chars);
                    appendShadow(chars);
                }
            }
            return true;
        }

        if (keyCode == KeyEvent.KEYCODE_DEL) {
            synchronized (imeLock) {
                if (action == KeyEvent.ACTION_DOWN) {
                    backspaceKeyDown = true;
                    deleteBackward(1);
                } else if (action == KeyEvent.ACTION_UP) {
                    // Some soft keyboards send a lone key-up for a short tap.
                    // A regular down/up pair has already emitted its delete.
                    if (!backspaceKeyDown && !event.isCanceled()) {
                        deleteBackward(1);
                    }
                    backspaceKeyDown = false;
                }
            }
            return true;
        }

        if (keyCode == KeyEvent.KEYCODE_ENTER || keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER) {
            if (action == KeyEvent.ACTION_DOWN) {
                synchronized (imeLock) {
                    composingText.setLength(0);
                    shadowText.setLength(0);
                }
                QuadNative.surfaceOnKeyDown(KeyEvent.KEYCODE_ENTER);
            } else if (action == KeyEvent.ACTION_UP) {
                QuadNative.surfaceOnKeyUp(KeyEvent.KEYCODE_ENTER);
            }
            return true;
        }

        if (action == KeyEvent.ACTION_DOWN) {
            if (keyCode != 0) {
                QuadNative.surfaceOnKeyDown(keyCode);
            }
            int cp = event.getUnicodeChar();
            if (cp == '\b' || cp >= 0x20) {
                synchronized (imeLock) {
                    applyKeyCharacter(cp);
                    lastDownKeyCode = keyCode;
                    lastDownEmittedChar = true;
                }
            } else {
                synchronized (imeLock) {
                    lastDownKeyCode = keyCode;
                    lastDownEmittedChar = false;
                }
            }
            return true;
        }

        if (action == KeyEvent.ACTION_UP) {
            if (keyCode != 0) {
                QuadNative.surfaceOnKeyUp(keyCode);
            }
            int cp = event.getUnicodeChar();
            synchronized (imeLock) {
                boolean alreadyEmitted = (lastDownKeyCode == keyCode && lastDownEmittedChar);
                lastDownEmittedChar = false;
                if (!alreadyEmitted && (cp == '\b' || cp >= 0x20)) {
                    applyKeyCharacter(cp);
                }
            }
            return true;
        }

        return false;
    }

    void onImeCommitText(CharSequence text) {
        replaceComposing(text, true);
    }

    void onImeSetComposingText(CharSequence text) {
        replaceComposing(text, false);
    }

    void onImeFinishComposing() {
        synchronized (imeLock) {
            composingText.setLength(0);
        }
    }

    void onImeDeleteSurrounding(int beforeLength, boolean inCodePoints) {
        if (beforeLength <= 0) {
            return;
        }
        synchronized (imeLock) {
            if (!inCodePoints && shadowText.length() > 0) {
                // Android's older API counts UTF-16 units, while Rust erases
                // Unicode scalar values. Include any part of a surrogate pair
                // in one delete, and retain the count beyond the cached suffix.
                int start = Math.max(0, shadowText.length() - beforeLength);
                if (start > 0 && Character.isLowSurrogate(shadowText.charAt(start))
                    && Character.isHighSurrogate(shadowText.charAt(start - 1))) {
                    start--;
                }
                beforeLength = shadowText.codePointCount(start, shadowText.length())
                    + Math.max(0, beforeLength - shadowText.length());
            }
            deleteBackward(beforeLength);
        }
    }

    private void deleteBackward(int count) {
        trimTrailingCodePoints(composingText, count);
        trimTrailingCodePoints(shadowText, count);
        for (int i = 0; i < count; i++) {
            QuadNative.surfaceOnCharacter(IME_BACKSPACE_CODEPOINT);
        }
    }

    private void applyKeyCharacter(int cp) {
        if (cp == '\b') {
            deleteBackward(1);
        } else {
            composingText.setLength(0);
            emitCodePoint(cp);
            appendShadowCodePoint(cp);
        }
    }

    void onImeEditorAction() {
        synchronized (imeLock) {
            composingText.setLength(0);
            shadowText.setLength(0);
        }
        QuadNative.surfaceOnKeyDown(KeyEvent.KEYCODE_ENTER);
        QuadNative.surfaceOnKeyUp(KeyEvent.KEYCODE_ENTER);
        if (getContext() instanceof MainActivity) {
            ((MainActivity) getContext()).showKeyboard(false);
        }
    }

    String getShadowBeforeCursor(int n) {
        if (n <= 0) {
            return "";
        }
        synchronized (imeLock) {
            int len = shadowText.length();
            if (len == 0) {
                return " ";
            }
            int start = Math.max(0, len - n);
            if (start > 0 && Character.isLowSurrogate(shadowText.charAt(start))
                && Character.isHighSurrogate(shadowText.charAt(start - 1))) {
                start++;
            }
            if (nativeImeMode() == 2) {
                StringBuilder mask = new StringBuilder(len - start);
                for (int i = start; i < len; i++) {
                    mask.append('*');
                }
                return mask.toString();
            }
            return shadowText.substring(start, len);
        }
    }

    private void replaceComposing(CharSequence rawText, boolean finish) {
        String next = rawText == null ? "" : rawText.toString();
        synchronized (imeLock) {
            if (!next.isEmpty() && next.charAt(0) == '\b' && next.replace("\b", "").isEmpty()) {
                deleteBackward(next.length());
                return;
            }
            String prev = composingText.toString();
            int[] prevCps = toCodePoints(prev);
            int[] nextCps = toCodePoints(next);

            int common = 0;
            int limit = Math.min(prevCps.length, nextCps.length);
            while (common < limit && prevCps[common] == nextCps[common]) {
                common++;
            }

            int backspaces = prevCps.length - common;
            if (backspaces > 0) {
                trimTrailingCodePoints(shadowText, backspaces);
                for (int i = 0; i < backspaces; i++) {
                    QuadNative.surfaceOnCharacter(IME_BACKSPACE_CODEPOINT);
                }
            }

            for (int i = common; i < nextCps.length; i++) {
                int cp = nextCps[i];
                if (cp == '\b') {
                    deleteBackward(1);
                } else {
                    emitCodePoint(cp);
                }
                if (cp == '\n' || cp == '\r') {
                    shadowText.setLength(0);
                } else if (cp >= 0x20) {
                    appendShadowCodePoint(cp);
                }
            }

            composingText.setLength(0);
            if (!finish && next.indexOf('\b') < 0) {
                composingText.append(next);
            }
        }
    }

    private void emitUnicodeString(String text) {
        int[] cps = toCodePoints(text);
        for (int cp : cps) {
            if (cp == '\b') {
                deleteBackward(1);
            } else {
                emitCodePoint(cp);
            }
        }
    }

    private void emitCodePoint(int cp) {
        if (cp == '\n' || cp == '\r') {
            QuadNative.surfaceOnKeyDown(KeyEvent.KEYCODE_ENTER);
            QuadNative.surfaceOnKeyUp(KeyEvent.KEYCODE_ENTER);
        } else if (cp >= 0x20) {
            QuadNative.surfaceOnCharacter(cp);
        }
    }

    private void appendShadow(String text) {
        int[] cps = toCodePoints(text);
        for (int cp : cps) {
            if (cp == '\n' || cp == '\r') {
                shadowText.setLength(0);
            } else if (cp >= 0x20) {
                appendShadowCodePoint(cp);
            }
        }
    }

    private void appendShadowCodePoint(int cp) {
        shadowText.appendCodePoint(cp);
        if (shadowText.length() > MAX_SHADOW_CHARS) {
            int start = shadowText.length() - MAX_SHADOW_CHARS;
            if (Character.isLowSurrogate(shadowText.charAt(start))) {
                start++;
            }
            shadowText.delete(0, start);
        }
    }

    private static void trimTrailingCodePoints(StringBuilder sb, int count) {
        int remaining = count;
        while (remaining > 0 && sb.length() > 0) {
            int lastIdx = sb.offsetByCodePoints(sb.length(), -1);
            sb.setLength(lastIdx);
            remaining--;
        }
    }

    private static int[] toCodePoints(String s) {
        int count = s.codePointCount(0, s.length());
        int[] out = new int[count];
        int offset = 0;
        for (int i = 0; i < count; i++) {
            int cp = s.codePointAt(offset);
            out[i] = cp;
            offset += Character.charCount(cp);
        }
        return out;
    }

    public Surface getNativeSurface() {
        return getHolder().getSurface();
    }

    private static class QuadInputConnection extends BaseInputConnection {
        private final QuadSurface surface;

        QuadInputConnection(QuadSurface targetView) {
            super(targetView, false);
            this.surface = targetView;
        }

        @Override
        public boolean commitText(CharSequence text, int newCursorPosition) {
            surface.onImeCommitText(text);
            return true;
        }

        @Override
        public boolean setComposingText(CharSequence text, int newCursorPosition) {
            surface.onImeSetComposingText(text);
            return true;
        }

        @Override
        public boolean finishComposingText() {
            surface.onImeFinishComposing();
            return true;
        }

        @Override
        public boolean setComposingRegion(int start, int end) {
            surface.onImeFinishComposing();
            return true;
        }

        @Override
        public boolean deleteSurroundingText(int beforeLength, int afterLength) {
            surface.onImeDeleteSurrounding(beforeLength, false);
            return true;
        }

        @Override
        public boolean deleteSurroundingTextInCodePoints(int beforeLength, int afterLength) {
            surface.onImeDeleteSurrounding(beforeLength, true);
            return true;
        }

        @Override
        public CharSequence getTextBeforeCursor(int n, int flags) {
            return surface.getShadowBeforeCursor(n);
        }

        @Override
        public CharSequence getTextAfterCursor(int n, int flags) {
            return "";
        }

        @Override
        public CharSequence getSelectedText(int flags) {
            return null;
        }

        @Override
        public boolean performEditorAction(int editorAction) {
            surface.onImeEditorAction();
            return true;
        }

        @Override
        public boolean sendKeyEvent(KeyEvent event) {
            return surface.handleKeyEvent(event);
        }

        @Override
        public boolean beginBatchEdit() {
            return true;
        }

        @Override
        public boolean endBatchEdit() {
            return true;
        }
    }

    private static final class SurroundingInputConnection extends QuadInputConnection {
        SurroundingInputConnection(QuadSurface surface) {
            super(surface);
        }

        @Override
        public SurroundingText getSurroundingText(int beforeLength, int afterLength, int flags) {
            CharSequence before = getTextBeforeCursor(beforeLength, flags);
            return new SurroundingText(before, before.length(), before.length(), -1);
        }
    }
}

class GameLayout
    extends FrameLayout
    implements View.OnApplyWindowInsetsListener {

    private final MainActivity activity;

    public GameLayout(MainActivity activity) {
        super(activity);
        this.activity = activity;
        setBackgroundColor(Color.BLACK);
        setOnApplyWindowInsetsListener(this);
    }

    @Override
    public WindowInsets onApplyWindowInsets(View v, WindowInsets insets) {
        // Fill the entire display edge-to-edge (ignore notch/cutout & gesture bars)
        // while still observing IME visibility for clean keyboard dismissal.
        MainActivity.nativeSetSafeInsets(0, 0, 0, 0);
        if (Build.VERSION.SDK_INT >= 30) {
            activity.onImeVisibilityChanged(insets.isVisible(WindowInsets.Type.ime()));
        }
        return insets;
    }
}

public class MainActivity extends Activity {

    private QuadSurface view;
    private boolean immersiveFullscreen = true;
    static native void nativeSetSafeInsets(int left, int top, int right, int bottom);

    static {
        System.loadLibrary("cuongbro_client_rust");
    }

    @Override
    public void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        this.requestWindowFeature(Window.FEATURE_NO_TITLE);
        applyFullscreen();

        view = new QuadSurface(this);
        GameLayout layout = new GameLayout(this);
        layout.addView(view, new FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT,
            FrameLayout.LayoutParams.MATCH_PARENT
        ));
        setContentView(layout);
        layout.post(() -> {
            applyFullscreen();
            layout.requestApplyInsets();
        });

        QuadNative.activityOnCreate(this);
    }

    @Override
    protected void onResume() {
        super.onResume();
        applyFullscreen();
        QuadNative.activityOnResume();
    }

    @Override
    public void onBackPressed() {
        if (keyboardWanted) {
            hideKeyboardFromBack();
            return;
        }
        // Route Android Back gesture/button to Rust as Escape so it closes
        // open modals, chat, or panels instead of immediately killing the game.
        QuadNative.surfaceOnKeyDown(KeyEvent.KEYCODE_ESCAPE);
        QuadNative.surfaceOnKeyUp(KeyEvent.KEYCODE_ESCAPE);
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus && immersiveFullscreen) {
            applyFullscreen();
        }
    }

    @Override
    protected void onStop() {
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        QuadNative.activityOnDestroy();
    }

    @Override
    protected void onPause() {
        super.onPause();
        QuadNative.activityOnPause();
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
    }

    public void setFullScreen(final boolean fullscreen) {
        runOnUiThread(new Runnable() {
            @Override
            public void run() {
                immersiveFullscreen = fullscreen;
                applyFullscreen();
            }
        });
    }

    private void applyFullscreen() {
        Window window = getWindow();
        View decor = window.getDecorView();
        int flags = View.SYSTEM_UI_FLAG_LAYOUT_STABLE
            | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
            | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
            | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
            | View.SYSTEM_UI_FLAG_FULLSCREEN
            | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
        decor.setSystemUiVisibility(immersiveFullscreen ? flags : 0);
        window.setFlags(immersiveFullscreen ? LayoutParams.FLAG_FULLSCREEN : 0,
            LayoutParams.FLAG_FULLSCREEN);
        if (Build.VERSION.SDK_INT >= 28) {
            LayoutParams attributes = window.getAttributes();
            int cutoutMode = LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_DEFAULT;
            if (immersiveFullscreen) {
                cutoutMode = Build.VERSION.SDK_INT >= 30
                    ? LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                    : LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            }
            if (attributes.layoutInDisplayCutoutMode != cutoutMode) {
                attributes.layoutInDisplayCutoutMode = cutoutMode;
                window.setAttributes(attributes);
            }
        }
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(!immersiveFullscreen);
            android.view.WindowInsetsController controller = window.getInsetsController();
            if (controller != null) {
                if (immersiveFullscreen) {
                    controller.setSystemBarsBehavior(
                        android.view.WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                    );
                    controller.hide(WindowInsets.Type.systemBars());
                } else {
                    controller.show(WindowInsets.Type.systemBars());
                }
            }
        }
    }

    private volatile boolean keyboardWanted = false;
    private boolean imeVisible = false;
    private static native void nativeImeDismissed();

    void onImeVisibilityChanged(boolean visible) {
        boolean closed = imeVisible && !visible;
        imeVisible = visible;
        if (closed && keyboardWanted) {
            keyboardWanted = false;
            nativeImeDismissed();
        }
        if (closed && immersiveFullscreen && hasWindowFocus() && view != null) {
            view.post(this::applyFullscreen);
        }
    }

    boolean wantsKeyboard() {
        return keyboardWanted;
    }

    void hideKeyboardFromBack() {
        showKeyboard(false);
        nativeImeDismissed();
    }

    public void showKeyboard(final boolean show) {
        keyboardWanted = show;
        runOnUiThread(new Runnable() {
            @Override
            public void run() {
                InputMethodManager imm =
                    (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
                if (imm == null || view == null) {
                    return;
                }
                if (show && keyboardWanted) {
                    view.resetComposing();
                    view.setFocusable(true);
                    view.setFocusableInTouchMode(true);
                    view.requestFocus();
                    imm.restartInput(view);
                    if (!imm.showSoftInput(view, InputMethodManager.SHOW_IMPLICIT)) {
                        view.postDelayed(new Runnable() {
                            @Override
                            public void run() {
                                if (keyboardWanted && view != null) {
                                    view.requestFocus();
                                    imm.showSoftInput(view, InputMethodManager.SHOW_IMPLICIT);
                                }
                            }
                        }, 80);
                    }
                } else {
                    view.resetComposing();
                    imm.hideSoftInputFromWindow(view.getWindowToken(), 0);
                }
            }
        });
    }

    public String getClipboardText() {
        ClipboardManager clipboard =
            (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);

        if (clipboard == null || !clipboard.hasPrimaryClip()) {
            return null;
        }

        ClipData primaryClip = clipboard.getPrimaryClip();
        if (primaryClip == null || primaryClip.getItemCount() < 1) {
            return null;
        }

        CharSequence clipData = primaryClip.getItemAt(0).getText();
        if (clipData == null) {
            return null;
        }

        return clipData.toString();
    }

    public void setClipboardText(String text) {
        ClipboardManager clipboard =
            (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
        if (clipboard == null) {
            return;
        }
        ClipData clip = ClipData.newPlainText("label", text);
        clipboard.setPrimaryClip(clip);
    }
}
