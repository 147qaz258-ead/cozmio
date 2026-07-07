export function brandMarkSvg(size = 64) {
    const dimension = Number.isFinite(size) && size > 0 ? size : 64;

    return `
        <svg width="${dimension}" height="${dimension}" viewBox="0 0 64 64" aria-hidden="true" focusable="false">
            <rect x="4" y="4" width="56" height="56" rx="16" fill="#152033" />
            <path d="M44.5 18.5C40.7 16.2 36.4 15 31.8 15C22.4 15 15 22.4 15 31.8C15 41.2 22.4 48.6 31.8 48.6C36.5 48.6 40.9 47.1 44.5 44.5" fill="none" stroke="#63d9e8" stroke-width="5" stroke-linecap="round" />
            <path d="M42.3 21.1C44.7 22.4 46.7 24.5 48.2 27" fill="none" stroke="#f2c86b" stroke-width="3.2" stroke-linecap="round" opacity="0.9" />
            <circle cx="45" cy="20.5" r="4.2" fill="#f2b35d" />
            <circle cx="23" cy="42" r="2.8" fill="#f8fbff" opacity="0.96" />
            <circle cx="18.5" cy="23" r="1.6" fill="#8fdcf0" opacity="0.75" />
        </svg>
    `;
}
