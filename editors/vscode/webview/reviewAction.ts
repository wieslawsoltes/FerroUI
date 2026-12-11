export function bindReviewAction(button: HTMLButtonElement, invoke: () => void): void {
    button.onclick = () => {
        if (!button.disabled && button.getAttribute('aria-disabled') !== 'true') invoke();
    };
}

/** Unavailable actions leave the Tab order without discarding existing keyboard focus. */
export function setReviewActionDisabled(button: HTMLButtonElement, disabled: boolean): void {
    button.disabled = false;
    button.tabIndex = disabled ? -1 : 0;
    button.setAttribute('aria-disabled', String(disabled));
}
