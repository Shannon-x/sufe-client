<script setup lang="ts">
import {
  IconActivity, IconArrowDown, IconArrowRight, IconArrowUp, IconBell,
  IconChartDonut, IconCheck, IconChevronRight, IconClock, IconCopy, IconCreditCard,
  IconFocusCentered, IconGift, IconHeadphones, IconHelpCircle, IconHome,
  IconInfoCircle, IconKeyboard, IconLayoutDashboard, IconLink, IconLock, IconLogout,
  IconMapPin, IconMenu2, IconMessageCircle, IconMinus, IconMoon, IconPlus,
  IconPower, IconReceipt, IconRefresh, IconRoute, IconSearch, IconSend, IconSettings,
  IconShieldCheck, IconShoppingBag, IconSpeakerphone, IconStar, IconSun,
  IconTerminal2, IconTrash, IconUser, IconUsers, IconWallet, IconWorld, IconX,
  IconAntennaBars5,
} from '@tabler/icons-vue';

withDefaults(defineProps<{ name: string; size?: number | string }>(), { size: 20 });

const icons: Record<string, typeof IconWorld> = {
  activity: IconActivity, arrow: IconArrowRight, down: IconArrowDown, up: IconArrowUp,
  bell: IconBell, check: IconCheck, chevron: IconChevronRight,
  clock: IconClock, copy: IconCopy, card: IconCreditCard, data: IconChartDonut,
  fit: IconFocusCentered, gift: IconGift, headphones: IconHeadphones, help: IconHelpCircle,
  home: IconHome, info: IconInfoCircle, keyboard: IconKeyboard, grid: IconLayoutDashboard,
  link: IconLink, lock: IconLock, logout: IconLogout, menu: IconMenu2, chat: IconMessageCircle,
  minus: IconMinus, moon: IconMoon, pin: IconMapPin, plus: IconPlus, power: IconPower,
  receipt: IconReceipt, refresh: IconRefresh, rules: IconRoute,
  search: IconSearch, send: IconSend, settings: IconSettings, shield: IconShieldCheck,
  bag: IconShoppingBag, signal: IconAntennaBars5, speaker: IconSpeakerphone, star: IconStar, sun: IconSun,
  terminal: IconTerminal2, trash: IconTrash, user: IconUser, users: IconUsers,
  wallet: IconWallet, globe: IconWorld, close: IconX,
};
</script>

<template>
  <component :is="icons[name] ?? IconWorld" :size="size" stroke="1.75" aria-hidden="true" focusable="false" />
</template>
