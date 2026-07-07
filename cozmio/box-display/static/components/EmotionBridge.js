/**
 * EmotionBridge - Maps WebSocket DisplayState to eye emotion names.
 * Pure function, no internal state.
 */

const FRESH_SUCCESS_SECONDS = 10;
const FRESH_FAILURE_SECONDS = 30;
const HEARTBEAT_STALE_SECONDS = 90;

/**
 * Derive eye emotion from display state.
 * @param {object|null} displayState - Parsed WebSocket DisplayState JSON
 * @returns {string} Emotion name: neutral|happy|angry|sleepy|effort|wide|look_down|look_up|look_side
 */
export function deriveEyeEmotion(displayState) {
    if (!displayState) return 'sleepy';

    const connected = displayState.connected === true;
    const workerStatus = displayState.worker_status ?? null;
    const modelStatus = displayState.model_status ?? null;
    const currentInference = displayState.current_inference ?? null;
    const lastInference = displayState.last_inference ?? null;
    const lastHeartbeatTs = displayState.last_heartbeat_ts ?? null;

    // Priority 1-3: Connection / worker offline
    if (!connected || workerStatus === null || workerStatus.status !== 'online') {
        return 'sleepy';
    }

    // Priority 4: Active inference
    if (currentInference !== null) {
        return 'effort';
    }

    // Priority 5: Model loading
    if (modelStatus && modelStatus.runtime_status === 'loading') {
        return 'effort';
    }

    const nowSeconds = Math.floor(Date.now() / 1000);

    // Priority 6: Recent failure (< 30s)
    if (lastInference && lastInference.success === false && lastInference.ts) {
        const age = nowSeconds - lastInference.ts;
        if (age >= 0 && age < FRESH_FAILURE_SECONDS) {
            return 'angry';
        }
    }

    // Priority 7: Recent success (< 10s)
    if (lastInference && lastInference.success === true && lastInference.ts) {
        const age = nowSeconds - lastInference.ts;
        if (age >= 0 && age < FRESH_SUCCESS_SECONDS) {
            return 'happy';
        }
    }

    // Priority 8: Heartbeat stale
    if (lastHeartbeatTs && Number.isFinite(lastHeartbeatTs)) {
        const heartbeatAge = nowSeconds - lastHeartbeatTs;
        if (heartbeatAge > HEARTBEAT_STALE_SECONDS) {
            return 'look_down';
        }
    }

    // Priority 9: Default
    return 'neutral';
}
