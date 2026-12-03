<script setup lang="ts">
import {
  IconActivity, IconArrowDown, IconArrowRight, IconArrowUp, IconBell, IconBolt,
  IconCheck, IconChevronRight, IconClock, IconCopy, IconCreditCard, IconGift,
  IconHeadphones, IconHome, IconInfoCircle, IconLayoutDashboard, IconLink,
  IconLock, IconLogout, IconMenu2, IconMessageCircle, IconMoon, IconPlus,
  IconPower, IconRefresh, IconRoute, IconSearch, IconSend, IconSettings,
  IconShieldCheck, IconShoppingBag, IconStar, IconSun,
  IconTerminal2, IconTrash, IconUser, IconUsers, IconWallet, IconWorld, IconX,
  IconAntennaBars5,
} from '@tabler/icons-vue';

withDefaults(defineProps<{ name: string; size?: number | string }>(), { size: 20 });

const icons: Record<string, typeof IconWorld> = {
  activity: IconActivity, arrow: IconArrowRight, down: IconArrowDown, up: IconArrowUp,
  bell: IconBell, lightning: IconBolt, check: IconCheck, chevron: IconChevronRight,
  clock: IconClock, copy: IconCopy, card: IconCreditCard, gift: IconGift,
  headphones: IconHeadphones, home: IconHome, info: IconInfoCircle, grid: IconLayoutDashboard,
  link: IconLink, lock: IconLock, logout: IconLogout, menu: IconMenu2, chat: IconMessageCircle,
  moon: IconMoon, plus: IconPlus, power: IconPower, refresh: IconRefresh, rules: IconRoute,
  search: IconSearch, send: IconSend, settings: IconSettings, shield: IconShieldCheck,
  bag: IconShoppingBag, signal: IconAntennaBars5, star: IconStar, sun: IconSun,
  terminal: IconTerminal2, trash: IconTrash, user: IconUser, users: IconUsers,
  wallet: IconWallet, globe: IconWorld, close: IconX,
};
</script>

<template>
  <component :is="icons[name] ?? IconWorld" :size="size" stroke="1.65" aria-hidden="true" focusable="false" />
</template>
