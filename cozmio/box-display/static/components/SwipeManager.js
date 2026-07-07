/**
 * SwipeManager - CSS scroll-snap based horizontal screen swiping.
 * Supports nav dots and edge click zones for navigation.
 */

/**
 * Initialize swipe manager on a container element.
 * @param {HTMLElement} container - The .swipe-container element
 * @returns {{ goTo: (index: number) => void, getCurrentIndex: () => number, destroy: () => void }}
 */
export function initSwipeManager(container) {
    const screens = container.querySelectorAll('.swipe-screen');
    const navDots = document.querySelectorAll('.nav-dot');
    const edgeLeft = document.getElementById('edge-left');
    const edgeRight = document.getElementById('edge-right');

    let currentIndex = 0;

    function goTo(index) {
        if (index < 0 || index >= screens.length) return;
        screens[index].scrollIntoView({ behavior: 'smooth', inline: 'start' });
        currentIndex = index;
        updateDots();
    }

    function getCurrentIndex() {
        return currentIndex;
    }

    function updateDots() {
        navDots.forEach((dot, i) => {
            dot.classList.toggle('active', i === currentIndex);
        });
    }

    // Detect current screen from scroll position
    function onScroll() {
        const scrollLeft = container.scrollLeft;
        const containerWidth = container.clientWidth;
        const newIndex = Math.round(scrollLeft / containerWidth);
        if (newIndex !== currentIndex && newIndex >= 0 && newIndex < screens.length) {
            currentIndex = newIndex;
            updateDots();
        }
    }

    // Nav dot clicks
    function onDotClick(e) {
        const index = parseInt(e.currentTarget.dataset.index, 10);
        if (!isNaN(index)) goTo(index);
    }

    // Edge zone clicks
    function onEdgeLeft() { goTo(0); }
    function onEdgeRight() { goTo(1); }

    // Bind events
    container.addEventListener('scroll', onScroll, { passive: true });
    navDots.forEach(dot => dot.addEventListener('click', onDotClick));
    if (edgeLeft) edgeLeft.addEventListener('click', onEdgeLeft);
    if (edgeRight) edgeRight.addEventListener('click', onEdgeRight);

    return {
        goTo,
        getCurrentIndex,
        destroy() {
            container.removeEventListener('scroll', onScroll);
            navDots.forEach(dot => dot.removeEventListener('click', onDotClick));
            if (edgeLeft) edgeLeft.removeEventListener('click', onEdgeLeft);
            if (edgeRight) edgeRight.removeEventListener('click', onEdgeRight);
        }
    };
}
