## Install

Download **Maintrail-setup.exe** below and run it. Maintrail runs on 64-bit Windows, the only platform it is built and tested on today.

The installer isn't code-signed, so Windows SmartScreen may say "Windows protected your PC". To continue, choose **More info**, then **Run anyway**. If Smart App Control is turned on, Windows can block unsigned apps completely.

### Check your download

In PowerShell, from the folder you downloaded it to:

```powershell
(Get-FileHash .\Maintrail-setup.exe -Algorithm SHA256).Hash
```

It should print this value, in upper or lower case:

```text
{{SHA256}}
```
