<script lang="ts">
  import { i18n } from "$lib/stores/i18n.svelte";
  import { availableLocales, localeNames } from "$lib/i18n";
  import { themeStore, type ThemePref } from "$lib/stores/theme.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { Moon, Sun, Monitor } from "lucide-svelte";
  import SettingsCard from "./SettingsCard.svelte";
  import SettingRow from "./SettingRow.svelte";
  import { segment } from "./styles";

  const themes: { value: ThemePref; label: () => string; icon: typeof Moon }[] = [
    { value: "dark", label: () => i18n.t.themeDark, icon: Moon },
    { value: "light", label: () => i18n.t.themeLight, icon: Sun },
    { value: "system", label: () => i18n.t.themeSystem, icon: Monitor },
  ];
</script>

<div class="space-y-4">
  <SettingsCard title={i18n.t.appearance}>
    <SettingRow label={i18n.t.language}>
      <div class="grid grid-cols-3 gap-1.5">
        {#each availableLocales as locale}
          <button onclick={() => i18n.setLocale(locale)} class={segment(i18n.locale === locale)}>{localeNames[locale]}</button>
        {/each}
      </div>
    </SettingRow>
    <SettingRow label={i18n.t.theme}>
      <div class="grid grid-cols-3 gap-1.5">
        {#each themes as th}
          {@const Icon = th.icon}
          <button data-theme-option={th.value} onclick={() => themeStore.set(th.value)} class="{segment(themeStore.pref === th.value)} flex items-center justify-center gap-1.5">
            <Icon size={12} />
            {th.label()}
          </button>
        {/each}
      </div>
    </SettingRow>
    <SettingRow label={i18n.t.authorPhotos} hint={i18n.t.authorPhotosHint}>
      <div class="flex justify-end">
        <input data-avatars-setting type="checkbox" class="h-4 w-4 accent-accent" checked={uiStore.showAvatars} onchange={(e) => uiStore.setShowAvatars(e.currentTarget.checked)} />
      </div>
    </SettingRow>
  </SettingsCard>

  <SettingsCard title={i18n.t.diffDefaults}>
    <SettingRow label={i18n.t.wordDiff} hint={i18n.t.wordDiffHint}>
      <div class="flex justify-end">
        <input type="checkbox" class="h-4 w-4 accent-accent" checked={uiStore.wordDiff} onchange={(e) => uiStore.setWordDiff(e.currentTarget.checked)} />
      </div>
    </SettingRow>
    <SettingRow label={i18n.t.ignoreWhitespace} hint={i18n.t.ignoreWhitespaceHint}>
      <div class="flex justify-end">
        <input type="checkbox" class="h-4 w-4 accent-accent" checked={uiStore.ignoreWhitespace} onchange={(e) => uiStore.setIgnoreWhitespace(e.currentTarget.checked)} />
      </div>
    </SettingRow>
  </SettingsCard>
</div>
