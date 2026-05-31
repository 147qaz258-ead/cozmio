/**
 * EyeCanvas - Canvas-based animated eye system for Cozmio Box kiosk.
 * Extracted from code_artifact.html prototype.
 * Provides Spring physics, Eye state, Actor rendering, and emotion presets.
 */

const sleep = ms => new Promise(r => setTimeout(r, ms));

export class Spring {
    constructor(val, stiffness = 0.15, damping = 0.75) {
        this.val = val || 0;
        this.target = val || 0;
        this.vel = 0;
        this.stiffness = stiffness;
        this.damping = damping;
    }
    update() {
        if (isNaN(this.target)) this.target = 0;
        if (isNaN(this.val)) this.val = 0;
        let force = (this.target - this.val) * this.stiffness;
        this.vel = (this.vel + force) * this.damping;
        this.val += this.vel;
        if (isNaN(this.val)) this.val = 0;
    }
}

export class Eye {
    constructor(dirMultiplier) {
        this.dirMultiplier = dirMultiplier;
        this.x = new Spring(0, 0.1, 0.7);
        this.y = new Spring(0, 0.1, 0.7);
        this.w = new Spring(120, 0.2, 0.7);
        this.h = new Spring(180, 0.2, 0.7);
        this.topLid = new Spring(0, 0.2, 0.7);
        this.bottomLid = new Spring(0, 0.2, 0.7);
        this.rotation = new Spring(0, 0.1, 0.7);
        this.borderRadius = new Spring(60, 0.1, 0.8);
    }
    update() {
        this.x.update(); this.y.update(); this.w.update(); this.h.update();
        this.topLid.update(); this.bottomLid.update(); this.rotation.update(); this.borderRadius.update();
    }
}

export const emotions = {
    neutral: { w: 100, h: 160, topLid: 0, bottomLid: 0, rotation: 0 },
    happy: { w: 120, h: 140, topLid: 20, bottomLid: 80, rotation: 0.1 },
    angry: { w: 100, h: 140, topLid: 60, bottomLid: 0, rotation: 0.3 },
    sleepy: { w: 100, h: 160, topLid: 100, bottomLid: 20, rotation: 0 },
    effort: { w: 80, h: 100, topLid: 30, bottomLid: 30, rotation: 0.1 },
    wide: { w: 120, h: 180, topLid: -10, bottomLid: -10, rotation: 0 },
    look_down: { w: 90, h: 120, topLid: 40, bottomLid: 0, rotation: 0.05 },
    look_up: { w: 90, h: 120, topLid: 0, bottomLid: 40, rotation: 0.05 },
    look_side: { w: 90, h: 140, topLid: 20, bottomLid: 0, rotation: 0 }
};

export class Actor {
    constructor(isMain = false, theme = { hex: '#00ffff', rgb: '0, 255, 255' }, role = 'coder') {
        this.isMain = isMain;
        this.theme = theme;
        this.role = role;

        this.worldX = new Spring(0, 0.1, 0.7);
        this.worldY = new Spring(0, 0.1, 0.7);

        this.eyeSpacing = new Spring(isMain ? 120 : 35, 0.1, 0.7);
        this.eyeScale = new Spring(isMain ? 1.0 : 0.45, 0.1, 0.7);

        this.actorOpacity = new Spring(1, 0.1, 0.7);
        this.bodyOpacity = new Spring(isMain ? 0 : 1, 0.05, 0.8);
        this.bodyScale = new Spring(isMain ? 0.5 : 1, 0.1, 0.7);

        this.scenario = 'idle';
        this.currentPullEdge = 'bottom';
        this.propPull = new Spring(0, 0.05, 0.5);
        this.globalShake = 0;
        this.typeHandOffsetL = new Spring(0, 0.8, 0.3);
        this.typeHandOffsetR = new Spring(0, 0.8, 0.3);
        this.bubbleScale = new Spring(0, 0.1, 0.6);
        this.snotBubble = new Spring(0, 0.05, 0.8);
        this.currentComplaint = "";

        this.eyeL = new Eye(-1);
        this.eyeR = new Eye(1);
        this.currentEmotion = 'neutral';

        this.saccadeOffsetX = 0;
        this.saccadeOffsetY = 0;

        // Track emotion source: 'idle' from wander, 'ws' from WebSocket
        this._emotionSource = 'idle';

        this.startAutonomousBehaviors();
    }

    setEmotion(emotionName, force = false) {
        if (this._storyPlaying && !force) return;
        this.currentEmotion = emotionName;
        const state = emotions[emotionName] || emotions.neutral;

        if (state.w !== undefined) this.eyeL.w.target = state.w;
        if (state.h !== undefined) this.eyeL.h.target = state.h;
        if (state.topLid !== undefined) this.eyeL.topLid.target = state.topLid;
        if (state.bottomLid !== undefined) this.eyeL.bottomLid.target = state.bottomLid;
        if (state.rotation !== undefined) this.eyeL.rotation.target = -state.rotation;

        if (state.w !== undefined) this.eyeR.w.target = state.w;
        if (state.h !== undefined) this.eyeR.h.target = state.h;
        if (state.topLid !== undefined) this.eyeR.topLid.target = state.topLid;
        if (state.bottomLid !== undefined) this.eyeR.bottomLid.target = state.bottomLid;
        if (state.rotation !== undefined) this.eyeR.rotation.target = state.rotation;

        this.snotBubble.target = (emotionName === 'sleepy') ? 1 : 0;
    }

    startAutonomousBehaviors() {
        // Blink: normal blink every 2-6s
        const blink = () => {
            if (this.scenario !== 'effort') {
                const pTL = this.eyeL.topLid.target, pTR = this.eyeR.topLid.target;
                const pBL = this.eyeL.bottomLid.target, pBR = this.eyeR.bottomLid.target;
                this.eyeL.topLid.target = this.eyeL.h.val / 2 + 10; this.eyeL.bottomLid.target = this.eyeL.h.val / 2 + 10;
                this.eyeR.topLid.target = this.eyeR.h.val / 2 + 10; this.eyeR.bottomLid.target = this.eyeR.h.val / 2 + 10;
                setTimeout(() => {
                    this.eyeL.topLid.target = pTL; this.eyeR.topLid.target = pTR;
                    this.eyeL.bottomLid.target = pBL; this.eyeR.bottomLid.target = pBR;
                }, 100);
            }
            this._blinkTimer = setTimeout(blink, 2000 + Math.random() * 4000);
        };

        // Saccade: quick eye jitter for realism
        const saccade = () => {
            if (this.scenario === 'idle' || this.scenario === 'reading') {
                this.saccadeOffsetX = (Math.random() - 0.5) * 15;
                this.saccadeOffsetY = (Math.random() - 0.5) * 10;
            }
            this._saccadeTimer = setTimeout(saccade, 500 + Math.random() * 1500);
        };

        // Idle wander: periodically shift to a random curious emotion then back
        // Skip if character peek is active (bodyOpacity > 0) to avoid conflicts
        const idleWander = () => {
            if (this.scenario === 'idle' && !this._storyPlaying && this._emotionSource !== 'ws' && this.bodyOpacity.val < 0.05) {
                const wanderEmotions = ['wide', 'look_side', 'look_up'];
                const pick = wanderEmotions[Math.floor(Math.random() * wanderEmotions.length)];
                this.setEmotion(pick, true);
                setTimeout(() => {
                    if (this.scenario === 'idle' && !this._storyPlaying && this._emotionSource !== 'ws') {
                        this.setEmotion('neutral', true);
                    }
                }, 800 + Math.random() * 1200);
            }
            this._wanderTimer = setTimeout(idleWander, 8000 + Math.random() * 15000);
        };

        // Double blink: occasional double-tap blink for extra life
        const doubleBlink = () => {
            if (this.scenario !== 'effort') {
                const doOneBlink = () => {
                    const pTL = this.eyeL.topLid.target, pTR = this.eyeR.topLid.target;
                    const pBL = this.eyeL.bottomLid.target, pBR = this.eyeR.bottomLid.target;
                    this.eyeL.topLid.target = this.eyeL.h.val / 2 + 10; this.eyeL.bottomLid.target = this.eyeL.h.val / 2 + 10;
                    this.eyeR.topLid.target = this.eyeR.h.val / 2 + 10; this.eyeR.bottomLid.target = this.eyeR.h.val / 2 + 10;
                    setTimeout(() => {
                        this.eyeL.topLid.target = pTL; this.eyeR.topLid.target = pTR;
                        this.eyeL.bottomLid.target = pBL; this.eyeR.bottomLid.target = pBR;
                    }, 80);
                };
                doOneBlink();
                setTimeout(doOneBlink, 200);
            }
            this._doubleBlinkTimer = setTimeout(doubleBlink, 12000 + Math.random() * 20000);
        };

        // Breathing variation: subtly change worldY spring params
        const breathVary = () => {
            if (this.scenario === 'idle') {
                this.worldY.stiffness = 0.08 + Math.random() * 0.06;
            }
            this._breathTimer = setTimeout(breathVary, 5000 + Math.random() * 8000);
        };

        // Character peek: occasionally show the little body/character briefly
        // Only fades the body in/out — eyes stay at full size
        const characterPeek = () => {
            if (this.scenario === 'idle' && !this._storyPlaying) {
                this.bodyOpacity.target = 0.5;
                this.bodyScale.target = 0.7;
                setTimeout(() => {
                    if (this.scenario === 'idle' && !this._storyPlaying) {
                        this.bodyOpacity.target = 0;
                        this.bodyScale.target = 0.5;
                    }
                }, 3000 + Math.random() * 2000);
            }
            this._peekTimer = setTimeout(characterPeek, 25000 + Math.random() * 35000);
        };

        blink(); saccade(); idleWander(); doubleBlink(); breathVary(); characterPeek();
    }

    destroy() {
        clearTimeout(this._blinkTimer);
        clearTimeout(this._saccadeTimer);
        clearTimeout(this._wanderTimer);
        clearTimeout(this._doubleBlinkTimer);
        clearTimeout(this._breathTimer);
        clearTimeout(this._peekTimer);
    }

    update(mouseX, mouseY, width, height) {
        this.worldX.update(); this.worldY.update();
        this.eyeSpacing.update(); this.eyeScale.update();
        this.actorOpacity.update();
        this.bodyOpacity.update(); this.bodyScale.update();
        this.propPull.update();
        this.typeHandOffsetL.update(); this.typeHandOffsetR.update();
        this.bubbleScale.update();
        this.snotBubble.update();

        if (this.scenario === 'idle' && !this._storyPlaying && this.currentEmotion !== 'sleepy') {
            const mapX = width > 0 ? (mouseX / width) * 2 - 1 : 0;
            const mapY = height > 0 ? (mouseY / height) * 2 - 1 : 0;
            this.eyeL.x.target = mapX * 45 + this.saccadeOffsetX; this.eyeL.y.target = mapY * 40 + this.saccadeOffsetY;
            this.eyeR.x.target = mapX * 45 + this.saccadeOffsetX; this.eyeR.y.target = mapY * 40 + this.saccadeOffsetY;
        } else if (this.scenario === 'reading' || this.scenario === 'idle') {
            this.eyeL.x.target += (this.saccadeOffsetX * 0.1); this.eyeR.x.target += (this.saccadeOffsetX * 0.1);
        }

        this.eyeL.update(); this.eyeR.update();
    }

    draw(ctx, cx, cy) {
        if (this.actorOpacity.val < 0.01) return;

        let myCx = cx + this.worldX.val;
        let myCy = cy + this.worldY.val;

        if (this.bodyOpacity.val > 0.01) {
            ctx.save();
            ctx.translate(myCx, myCy);
            ctx.globalAlpha = this.bodyOpacity.val * this.actorOpacity.val;
            ctx.scale(this.bodyScale.val, this.bodyScale.val);

            ctx.fillStyle = `rgba(${this.theme.rgb}, 0.15)`;
            ctx.strokeStyle = `rgba(${this.theme.rgb}, 0.5)`;
            ctx.lineWidth = 3;
            ctx.beginPath();
            if (ctx.roundRect) ctx.roundRect(-80, -60, 160, 140, 45);
            ctx.fill(); ctx.stroke();

            if (this.role === 'ceo') {
                ctx.fillStyle = 'white';
                ctx.beginPath(); ctx.moveTo(-25, 45); ctx.lineTo(0, 65); ctx.lineTo(25, 45); ctx.fill();
                ctx.fillStyle = '#ff3333';
                ctx.beginPath(); ctx.moveTo(-8, 60); ctx.lineTo(8, 60); ctx.lineTo(0, 100); ctx.fill();
            } else if (this.role === 'intern') {
                ctx.fillStyle = '#ffaa00';
                ctx.beginPath(); ctx.arc(0, -60, 25, Math.PI, 0); ctx.fill();
                ctx.fillStyle = 'white'; ctx.fillRect(-2, -75, 4, 15);
                ctx.save();
                ctx.translate(0, -75);
                ctx.rotate(Date.now() / 100);
                ctx.fillStyle = '#aaaaaa';
                ctx.beginPath(); ctx.ellipse(0, 0, 25, 4, 0, 0, Math.PI * 2); ctx.fill();
                ctx.restore();
            }

            if (this.role !== 'intern') {
                ctx.fillStyle = `rgba(${this.theme.rgb}, 0.8)`;
                ctx.beginPath(); ctx.roundRect(-90, -20, 10, 40, 5); ctx.fill();
                ctx.beginPath(); ctx.roundRect(80, -20, 10, 40, 5); ctx.fill();
            }
            ctx.restore();
        }

        ctx.globalCompositeOperation = 'screen';
        this.drawEye(ctx, myCx, myCy, this.eyeL);
        this.drawEye(ctx, myCx, myCy, this.eyeR);
        ctx.globalCompositeOperation = 'source-over';

        if (this.bodyOpacity.val > 0.01 && this.role === 'coder') {
            ctx.save();
            ctx.translate(myCx, myCy);
            ctx.globalAlpha = this.bodyOpacity.val * this.actorOpacity.val;
            ctx.scale(this.bodyScale.val, this.bodyScale.val);
            ctx.strokeStyle = '#111';
            ctx.lineWidth = 6;
            ctx.beginPath(); if (ctx.roundRect) ctx.roundRect(-60, -25, 50, 45, 8); ctx.stroke();
            ctx.beginPath(); if (ctx.roundRect) ctx.roundRect(10, -25, 50, 45, 8); ctx.stroke();
            ctx.beginPath(); ctx.moveTo(-10, -5); ctx.lineTo(10, -5); ctx.stroke();
            ctx.beginPath(); ctx.moveTo(-60, -5); ctx.lineTo(-85, -5); ctx.stroke();
            ctx.beginPath(); ctx.moveTo(60, -5); ctx.lineTo(85, -5); ctx.stroke();
            ctx.restore();
        }

        if (this.snotBubble.val > 0.01) {
            ctx.save();
            // Position bubble near the right eye, following its actual position
            let rightEyeOffsetX = this.eyeSpacing.val * this.eyeR.dirMultiplier;
            let rightEyeX = myCx + rightEyeOffsetX + this.eyeR.x.val * this.eyeScale.val;
            let rightEyeY = myCy + this.eyeR.y.val * this.eyeScale.val;
            ctx.translate(rightEyeX + 20, rightEyeY + 20);
            ctx.globalAlpha = this.actorOpacity.val;
            let br = this.snotBubble.val * (15 + Math.sin(Date.now() / 300) * 8);
            ctx.fillStyle = 'rgba(255, 255, 255, 0.4)';
            ctx.strokeStyle = 'rgba(255, 255, 255, 0.8)';
            ctx.lineWidth = 2;
            ctx.beginPath(); ctx.arc(0, 0, br, 0, Math.PI * 2); ctx.fill(); ctx.stroke();
            ctx.fillStyle = 'white';
            ctx.beginPath(); ctx.arc(-br * 0.3, -br * 0.3, br * 0.2, 0, Math.PI * 2); ctx.fill();
            ctx.restore();
        }

        this.drawProps(ctx, myCx, myCy, cx, cy);
    }

    drawEye(ctx, myCx, myCy, eye) {
        ctx.save();
        ctx.globalAlpha = this.actorOpacity.val;
        let offsetX = this.eyeSpacing.val * eye.dirMultiplier;

        let breatheY = this.scenario === 'idle' ? Math.sin(Date.now() / 400 + offsetX) * 4 : 0;

        ctx.translate(myCx + offsetX + eye.x.val * this.eyeScale.val, myCy + eye.y.val * this.eyeScale.val + breatheY);
        ctx.rotate(eye.rotation.val);

        let velY = eye.y.vel + this.worldY.vel;
        let velX = eye.x.vel + this.worldX.vel;
        let stretchY = 1 + Math.abs(velY) * 0.015 - Math.abs(velX) * 0.005;
        let stretchX = 1 + Math.abs(velX) * 0.015 - Math.abs(velY) * 0.005;
        stretchX = Math.max(0.6, Math.min(1.4, stretchX));
        stretchY = Math.max(0.6, Math.min(1.4, stretchY));

        ctx.scale(this.eyeScale.val * stretchX, this.eyeScale.val * stretchY);

        let w = eye.w.val; let h = eye.h.val;
        let topOffset = eye.topLid.val; let bottomOffset = eye.bottomLid.val;

        ctx.beginPath();
        ctx.rect(-w / 2 - 120, -h / 2 + topOffset, w + 240, h - topOffset - bottomOffset);
        ctx.clip();

        ctx.fillStyle = this.theme.hex; ctx.shadowBlur = 30; ctx.shadowColor = this.theme.hex;
        ctx.beginPath();

        let safeRadius = Math.max(0, Math.min(eye.borderRadius.val, w / 2, h / 2));

        if (ctx.roundRect) {
            ctx.roundRect(-w / 2, -h / 2, w, h, safeRadius);
        } else {
            ctx.moveTo(-w / 2 + safeRadius, -h / 2);
            ctx.arcTo(w / 2, -h / 2, w / 2, h / 2, safeRadius);
            ctx.arcTo(w / 2, h / 2, -w / 2, h / 2, safeRadius);
            ctx.arcTo(-w / 2, h / 2, -w / 2, -h / 2, safeRadius);
            ctx.arcTo(-w / 2, -h / 2, w / 2, -h / 2, safeRadius);
        }
        ctx.fill();

        if (this.currentEmotion !== 'sleepy' && this.scenario !== 'effort') {
            ctx.shadowBlur = 0;
            ctx.fillStyle = 'rgba(255, 255, 255, 0.45)';
            ctx.beginPath();
            let hlOffsetX = -eye.x.val * 0.12 - w * 0.2;
            let hlOffsetY = -eye.y.val * 0.12 - h * 0.25;
            if (ctx.ellipse) {
                ctx.ellipse(hlOffsetX, hlOffsetY, w * 0.15, h * 0.08, -0.15, 0, Math.PI * 2);
                ctx.fill();
            }
        }
        ctx.restore();
    }

    drawProps(ctx, myCx, myCy, screenCx, screenCy) {
        let sx = (Math.random() - 0.5) * this.globalShake;
        let sy = (Math.random() - 0.5) * this.globalShake;

        ctx.save();
        ctx.globalAlpha = this.actorOpacity.val;
        ctx.translate(myCx + sx, myCy + sy);
        ctx.scale(this.bodyScale.val, this.bodyScale.val);

        if (this.scenario === 'pulling' || this.scenario === 'reading' || this.scenario === 'dropping') {
            ctx.fillStyle = `rgba(${this.theme.rgb}, 0.8)`;
            ctx.shadowBlur = 15; ctx.shadowColor = this.theme.hex;

            let val = this.propPull.val;
            let pullDist = 300 - val;
            let margin = 110;
            let dist = margin + pullDist;

            let scrW = 260, scrH = 260;
            let localRx = 0, localRy = 0;
            let h1x = -50, h1y = 0, h2x = 50, h2y = 0;

            if (this.currentPullEdge === 'bottom') {
                localRx = -scrW / 2; localRy = dist;
                h1x = -40; h2x = 40; h1y = localRy + 5; h2y = localRy + 5;
            } else if (this.currentPullEdge === 'top') {
                localRx = -scrW / 2; localRy = -dist - scrH;
                h1x = -40; h2x = 40; h1y = localRy + scrH - 5; h2y = localRy + scrH - 5;
            } else if (this.currentPullEdge === 'left') {
                localRy = -scrH / 2; localRx = -dist - scrW;
                h1y = -30; h2y = 30; h1x = localRx + scrW - 5; h2x = localRx + scrW - 5;
            } else if (this.currentPullEdge === 'right') {
                localRy = -scrH / 2; localRx = dist;
                h1y = -30; h2y = 30; h1x = localRx + 5; h2x = localRx + 5;
            }

            ctx.fillStyle = `rgba(${this.theme.rgb}, 0.1)`; ctx.strokeStyle = this.theme.hex; ctx.lineWidth = 3;
            ctx.beginPath();
            if (ctx.roundRect) ctx.roundRect(localRx, localRy, scrW, scrH, 15);
            ctx.fill(); ctx.stroke();

            if (val > 50) {
                if (this.role === 'ceo') {
                    ctx.fillStyle = '#ff3333'; ctx.fillRect(localRx + 40, localRy + scrH - 40, 40, -100);
                    ctx.fillStyle = '#ffaa00'; ctx.fillRect(localRx + 110, localRy + scrH - 40, 40, -150);
                    ctx.fillStyle = '#00ffaa'; ctx.fillRect(localRx + 180, localRy + scrH - 40, 40, -60);
                } else if (this.role === 'intern') {
                    ctx.fillStyle = 'rgba(255,255,255,0.8)';
                    ctx.beginPath();
                    ctx.moveTo(localRx + 100, localRy + 90);
                    ctx.lineTo(localRx + 100, localRy + 170);
                    ctx.lineTo(localRx + 170, localRy + 130);
                    ctx.fill();
                } else {
                    ctx.fillStyle = `rgba(${this.theme.rgb}, 0.3)`;
                    ctx.fillRect(localRx + 40, localRy + 60, scrW - 80, 15);
                    ctx.fillRect(localRx + 40, localRy + 100, scrW - 120, 15);
                    ctx.fillRect(localRx + 40, localRy + 140, scrW - 100, 15);
                }
            }

            if (this.scenario === 'pulling' || this.scenario === 'reading') {
                ctx.fillStyle = this.theme.hex;
                ctx.beginPath(); ctx.arc(h1x, h1y, 14, 0, Math.PI * 2); ctx.fill();
                ctx.beginPath(); ctx.arc(h2x, h2y, 14, 0, Math.PI * 2); ctx.fill();
            }
        }

        if (this.scenario === 'typing' || this.scenario === 'complaining') {
            ctx.strokeStyle = this.theme.hex; ctx.fillStyle = `rgba(${this.theme.rgb}, 0.05)`; ctx.lineWidth = 3;
            ctx.beginPath();
            ctx.moveTo(-60, 90); ctx.lineTo(60, 90); ctx.lineTo(100, 140); ctx.lineTo(-100, 140);
            ctx.closePath(); ctx.fill(); ctx.stroke();

            if (this.scenario === 'typing') {
                ctx.fillStyle = this.theme.hex;
                ctx.beginPath(); ctx.arc(-30, 110 + this.typeHandOffsetL.val, 12, 0, Math.PI * 2); ctx.fill();
                ctx.beginPath(); ctx.arc(30, 110 + this.typeHandOffsetR.val, 12, 0, Math.PI * 2); ctx.fill();
            }
        }

        if (this.bubbleScale.val > 0.01) {
            ctx.save();
            ctx.translate(90, -80);
            ctx.scale(this.bubbleScale.val, this.bubbleScale.val);
            ctx.fillStyle = 'rgba(255, 255, 255, 0.95)'; ctx.shadowBlur = 20; ctx.shadowColor = `rgba(${this.theme.rgb}, 0.3)`;
            ctx.beginPath();
            if (ctx.roundRect) ctx.roundRect(-100, -60, 200, 50, 20);
            ctx.moveTo(-20, -10); ctx.lineTo(-40, 20); ctx.lineTo(0, -10); ctx.fill();
            ctx.shadowBlur = 0; ctx.fillStyle = '#050505'; ctx.font = 'bold 14px "Segoe UI", sans-serif';
            ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
            ctx.fillText(this.currentComplaint, 0, -35);
            ctx.restore();
        }

        ctx.restore();
    }

    async morphToSmall() {
        this.scenario = 'jump_in';
        this.setEmotion('wide', true);
        this.worldY.target = -120; this.worldY.stiffness = 0.2;
        this.eyeSpacing.target = 35; this.eyeScale.target = 0.45;
        await sleep(200);
        this.bodyOpacity.target = 1; this.bodyScale.target = 1;
        this.worldY.target = 0;
        await sleep(500);
        this.scenario = 'idle';
    }

    async taskPull(edge = 'bottom') {
        this.currentPullEdge = edge;
        this.scenario = 'idle';

        if (edge === 'bottom') { this.setEmotion('look_down', true); this.eyeL.y.target = 60; this.eyeR.y.target = 60; }
        if (edge === 'top') { this.setEmotion('look_up', true); this.eyeL.y.target = -60; this.eyeR.y.target = -60; }
        if (edge === 'left') { this.setEmotion('look_side', true); this.eyeL.x.target = -80; this.eyeR.x.target = -80; }
        if (edge === 'right') { this.setEmotion('look_side', true); this.eyeL.x.target = 80; this.eyeR.x.target = 80; }
        await sleep(600);

        this.scenario = 'pulling';
        this.setEmotion('effort', true);
        this.propPull.target = 0; this.propPull.val = 0; this.propPull.stiffness = 0.03; this.propPull.damping = 0.5;

        for (let i = 0; i < 2; i++) {
            this.propPull.target += 100 + Math.random() * 50;
            this.globalShake = 6;
            await sleep(400);
            this.globalShake = 2; this.propPull.target -= 20;
            await sleep(300);
        }

        this.propPull.target = 300; this.globalShake = 10;
        await sleep(600);
        this.globalShake = 0;

        this.scenario = 'reading';
        this.setEmotion('wide', true);
        if (edge === 'left') { this.eyeL.x.target = -60; this.eyeR.x.target = -60; }
        if (edge === 'right') { this.eyeL.x.target = 60; this.eyeR.x.target = 60; }
        await sleep(1500);

        this.scenario = 'dropping';
        this.propPull.stiffness = 0.3; this.propPull.target = -100;
        await sleep(600);
        this.scenario = 'idle';
    }

    async taskTypeAndComplain(text, duration = 3000) {
        this.scenario = 'typing';
        this.setEmotion('look_down', true);
        this.eyeL.y.target = 40; this.eyeR.y.target = 40;

        let typingInterval = setInterval(() => {
            this.typeHandOffsetL.target = Math.random() * -25;
            this.typeHandOffsetR.target = Math.random() * -25;
        }, 80);

        await sleep(duration);
        clearInterval(typingInterval);
        this.typeHandOffsetL.target = 0; this.typeHandOffsetR.target = 0;

        this.scenario = 'complaining';
        this.setEmotion('look_side', true);
        this.eyeL.y.target = 0; this.eyeR.y.target = 0;
        this.currentComplaint = text;
        this.bubbleScale.target = 1;
        await sleep(2500);
        this.bubbleScale.target = 0;
        await sleep(300);
        this.scenario = 'idle';
    }

    async taskSleep() {
        this.setEmotion('sleepy', true);
        await sleep(3000);
        this.setEmotion('neutral', true);
    }

    async morphToBig() {
        this.scenario = 'jump_out';
        this.worldY.target = -120;
        this.bodyOpacity.target = 0;
        this.bodyScale.target = 0.5;
        await sleep(200);
        this.eyeSpacing.target = 120;
        this.eyeScale.target = 1.0;
        this.worldY.target = 0;
        this.scenario = 'idle';
        this.setEmotion('neutral', true);
    }

    async playSingleStory() {
        if (this._storyPlaying) return;
        this._storyPlaying = true;
        await this.morphToSmall();
        await this.taskPull('bottom');
        await this.taskTypeAndComplain("又改需求？我的CPU在燃烧");
        await this.morphToBig();
        this._storyPlaying = false;
    }

    async playMultiThreadStory() {
        // Multi-actor stories require external actor management
        // Simplified version: just do a solo sequence
        if (this._storyPlaying) return;
        this._storyPlaying = true;
        await this.morphToSmall();
        await this.taskPull('left');
        await this.taskTypeAndComplain("别催了本体在敲了！", 4000);
        await this.morphToBig();
        this._storyPlaying = false;
    }
}

/**
 * Create an eye screen on a canvas element.
 * @param {HTMLCanvasElement} canvas
 * @returns {{ actor: Actor, destroy: () => void }}
 */
export function createEyeScreen(canvas) {
    const ctx = canvas.getContext('2d');
    let width = 800;
    let height = 480;
    let mouseX = width / 2;
    let mouseY = height / 2;
    let animFrameId = null;

    const actor = new Actor(true);
    actor.setEmotion('neutral', true);

    function resize() {
        const parent = canvas.parentElement;
        if (parent) {
            const rect = parent.getBoundingClientRect();
            width = rect.width || 800;
            height = rect.height || 480;
        } else {
            width = window.innerWidth || 800;
            height = window.innerHeight || 480;
        }
        canvas.width = width;
        canvas.height = height;
        mouseX = width / 2;
        mouseY = height / 2;
    }

    function onMouseMove(e) {
        if (actor._storyPlaying) return;
        const rect = canvas.getBoundingClientRect();
        mouseX = e.clientX - rect.left;
        mouseY = e.clientY - rect.top;
    }

    function onClick(e) {
        if (actor._storyPlaying) return;
        actor.setEmotion('wide', true);
        actor.worldY.target = -30;
        actor.eyeScale.target = 1.1;
        setTimeout(() => {
            if (!actor._storyPlaying) {
                actor.worldY.target = 0;
                actor.eyeScale.target = 1.0;
                actor.setEmotion('neutral');
            }
        }, 400);
    }

    function animate() {
        // Always check if canvas size needs updating (handles scroll-snap visibility changes)
        const parent = canvas.parentElement;
        if (parent) {
            const rect = parent.getBoundingClientRect();
            const newW = rect.width || 800;
            const newH = rect.height || 480;
            if (newW !== width || newH !== height) {
                width = newW;
                height = newH;
                canvas.width = width;
                canvas.height = height;
            }
        }

        // Skip rendering if canvas is off-screen (e.g. scrolled to status page)
        if (width < 10 || height < 10) {
            animFrameId = requestAnimationFrame(animate);
            return;
        }

        ctx.clearRect(0, 0, width, height);
        const cx = width / 2;
        const cy = height / 2;

        actor.update(mouseX, mouseY, width, height);
        actor.draw(ctx, cx, cy);

        animFrameId = requestAnimationFrame(animate);
    }

    // Bind events
    const container = canvas.parentElement || canvas;
    container.addEventListener('mousemove', onMouseMove);
    container.addEventListener('click', onClick);
    window.addEventListener('resize', resize);

    resize();
    animate();

    return {
        actor,
        destroy() {
            if (animFrameId) cancelAnimationFrame(animFrameId);
            container.removeEventListener('mousemove', onMouseMove);
            container.removeEventListener('click', onClick);
            window.removeEventListener('resize', resize);
            actor.destroy();
        }
    };
}
