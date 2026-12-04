FerroRibbon native command collation uses a fixed case-insensitive ICU profile for
ribbon-search label ordering and customization catalog sorting/filtering. The profile
data is adapted from .NET Foundation pal_collation.c v10.0.13, MIT license
(LICENSE-DOTNET-MIT). No CLR/BCL/runtime implementation or option-dispatch API is
included.

The macOS backend dynamically links the operating system libicucore. ICU code or
binaries are not bundled. The ICU Unicode license is retained in LICENSE-ICU.

In the browser the same profile is applied over the browser's own Intl collation
(browser_text.js); the module carries no ICU code or data. Two small tables there follow
Unicode CLDR data (Unicode License v3, in LICENSE-ICU): the currencies of the regions with
their fraction digits (number_data.rs), and the order of the en_US_POSIX collation, which
not every browser applies (browser_text.js). With the `browser-icu` feature the browser
build links the ICU port of the Emscripten SDK and embeds a subset of its data (build.rs);
the ICU license is then packaged with the site.
