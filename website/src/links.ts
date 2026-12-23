export const REPO = "https://github.com/titaosahraoui/Maintrail";
/** GitHub sends this to the newest full release; the Release workflow gives every installer this name. */
export const INSTALLER = `${REPO}/releases/latest/download/Maintrail-setup.exe`;
export const RELEASE_NOTES = `${REPO}/releases/latest`;
export const MACOS_VOTE = `${REPO}/issues/83`;
export const LINUX_VOTE = `${REPO}/issues/84`;
export const source = (path: string) => `${REPO}/blob/main/${path}`;
