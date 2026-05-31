/**
 * KioskOrchestrator - Manages automatic page switching for kiosk mode.
 *
 * Since the kiosk has no mouse/keyboard, the orchestrator decides when to
 * show the status page vs the eye page based on:
 * 1. Worker state changes (inference starts/ends)
 * 2. Time-based rotation (show status briefly every N seconds)
 *
 * The eye page is always the "home" - status page appears as a visitor.
 */

const ROTATE_INTERVAL_MS = 45000;    // Show status every 45s
const STATUS_STAY_MS = 12000;        // Stay on status for 12s
const INFERENCE_STATUS_STAY_MS = 8000; // Stay on status during/after inference

export class KioskOrchestrator {
    /**
     * @param {import('./SwipeManager.js').SwipeManagerHandle} swipe
     * @param {import('./EyeCanvas.js').Actor} actor
     */
    constructor(swipe, actor) {
        this.swipe = swipe;
        this.actor = actor;
        this._rotateTimer = null;
        this._returnTimer = null;
        this._lastEmotion = 'neutral';
        this._isShowingStatus = false;
        this._enabled = true;

        // Start rotation cycle
        this._scheduleRotation();
    }

    /** Called from main.js whenever the WebSocket state updates */
    onStateUpdate(emotion, displayState) {
        if (!this._enabled) return;

        const prevEmotion = this._lastEmotion;
        this._lastEmotion = emotion;

        // Inference started → switch to status page
        if (emotion === 'effort' && prevEmotion !== 'effort') {
            this._showStatusPage(INFERENCE_STATUS_STAY_MS);
            return;
        }

        // Inference ended (happy/angry after effort) → stay on status a bit longer
        if ((emotion === 'happy' || emotion === 'angry') && prevEmotion === 'effort') {
            this._showStatusPage(STATUS_STAY_MS);
            return;
        }
    }

    /** Show the status page for a given duration, then return to eye */
    _showStatusPage(stayMs) {
        if (this._isShowingStatus) {
            // Already showing status, just extend the timer
            clearTimeout(this._returnTimer);
        } else {
            this._isShowingStatus = true;
            this.swipe.goTo(1);
        }

        this._returnTimer = setTimeout(() => {
            this._isShowingStatus = false;
            this.swipe.goTo(0);
        }, stayMs);

        // Reset rotation timer
        this._resetRotation();
    }

    _scheduleRotation() {
        this._rotateTimer = setTimeout(() => {
            if (!this._isShowingStatus && this._enabled) {
                this._showStatusPage(STATUS_STAY_MS);
            }
        }, ROTATE_INTERVAL_MS);
    }

    _resetRotation() {
        clearTimeout(this._rotateTimer);
        this._scheduleRotation();
    }

    destroy() {
        clearTimeout(this._rotateTimer);
        clearTimeout(this._returnTimer);
        this._enabled = false;
    }
}
