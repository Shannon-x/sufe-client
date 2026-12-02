<script setup lang="ts">
import { computed, onMounted, reactive, ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import {
  NButton,
  NCard,
  NDivider,
  NForm,
  NFormItem,
  NH1,
  NImage,
  NInput,
  NSpace,
  NText,
  useMessage,
  type FormInst,
  type FormRules,
} from "naive-ui";
import { useAuthStore } from "@/stores/auth";
import { useSiteStore } from "@/stores/site";
import { useThemeStore } from "@/stores/theme";
import { formatError } from "@/utils/error";
import CaptchaWidget from "@/components/CaptchaWidget.vue";

const { t } = useI18n();
const router = useRouter();
const route = useRoute();
const auth = useAuthStore();
const site = useSiteStore();
const theme = useThemeStore();
const message = useMessage();

const formRef = ref<FormInst | null>(null);
const captchaRef = ref<InstanceType<typeof CaptchaWidget> | null>(null);
const submitting = ref(false);
const submitError = ref("");
const captchaToken = ref<string | null>(null);

const model = reactive({
  email: "",
  password: "",
});

const rules = computed<FormRules>(() => ({
  email: [
    { required: true, trigger: ["blur"], message: t("login.fillAll") },
    { type: "email", trigger: ["blur"], message: t("register.invalidEmail") },
  ],
  password: { required: true, trigger: ["blur"], message: t("login.fillAll") },
}));

const siteConfig = computed(() => site.config);
const captchaRequired = computed(() => siteConfig.value?.is_captcha ?? false);
const captchaType = computed(() => siteConfig.value?.captcha_type ?? "");

onMounted(() => {
  site.ensure().catch(() => undefined);
});

async function resolveCaptcha(): Promise<string | undefined> {
  if (!captchaRequired.value) return undefined;
  if (captchaType.value === "recaptcha-v3") {
    return (await captchaRef.value?.execute("login")) ?? undefined;
  }
  return captchaToken.value ?? undefined;
}

async function onSubmit() {
  if (submitting.value) return;
  submitting.value = true;
  submitError.value = "";
  try {
    await formRef.value?.validate();
  } catch {
    submitting.value = false;
    return;
  }
  // If the panel admin enabled captcha but forgot the site key we can't
  // produce a token — surface that loudly. If the configured provider is
  // one this build doesn't know how to render, bypass the gate and let the
  // backend reject the submission with its own error.
  if (captchaRef.value?.misconfigured) {
    submitError.value = t("captcha.misconfigured");
    submitting.value = false;
    return;
  }
  try {
    const token = await resolveCaptcha();
    if (
      captchaRequired.value &&
      captchaType.value !== "recaptcha-v3" &&
      !token &&
      !captchaRef.value?.unsupported &&
      !captchaRef.value?.misconfigured
    ) {
      submitError.value = t("login.captchaRequired");
      return;
    }
    const summary = await auth.login({
      email: model.email.trim(),
      password: model.password,
      // Pass the provider tag + token; the Rust side routes the token into
      // the exact field the panel's CaptchaService reads (turnstile_token /
      // recaptcha_v3_token / recaptcha_data). Collapsing v3 into the v2
      // field was what broke Turnstile/v3 panels.
      captchaType: captchaRequired.value ? captchaType.value : undefined,
      captchaToken: token,
    });
    message.success(t("login.success", { email: summary.email }));
    const redirect = (route.query.redirect as string) || "/";
    if (redirect === "/" || redirect === "/home") {
      sessionStorage.setItem("xboard.autoConnectAfterLogin", "1");
    }
    router.push(redirect);
  } catch (e) {
    captchaRef.value?.reset();
    captchaToken.value = null;
    submitError.value = formatError(e, t);
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <div class="login-shell">
    <NCard class="login-card" :bordered="false" size="large">
      <div class="login-head">
        <NImage
          v-if="siteConfig?.logo"
          :src="siteConfig.logo"
          width="64"
          height="64"
          preview-disabled
          object-fit="contain"
          class="brand-logo"
        />
        <NH1 class="brand">{{ t("workspace.welcome") }}</NH1>
        <!-- Plain text only — never v-html — backend description is untrusted. -->
        <NText v-if="siteConfig?.app_description" depth="3">
          {{ siteConfig?.app_description }}
        </NText>
      </div>
      <NDivider />
      <NForm
        ref="formRef"
        @submit.prevent="onSubmit"
        :model="model"
        :rules="rules"
        label-placement="top"
        require-mark-placement="right-hanging"
        size="large"
      >
        <NFormItem :label="t('login.emailLabel')" path="email">
          <NInput
            v-model:value="model.email"
            type="text"
            :input-props="{ autocomplete: 'username', inputmode: 'email' }"
            placeholder="user@example.com"
            clearable
          />
        </NFormItem>
        <NFormItem :label="t('login.passwordLabel')" path="password">
          <NInput
            v-model:value="model.password"
            type="password"
            :input-props="{ autocomplete: 'current-password' }"
            show-password-on="mousedown"
            placeholder="••••••••"
          />
        </NFormItem>
        <CaptchaWidget
          v-if="siteConfig"
          ref="captchaRef"
          :site-config="siteConfig"
          @token="(v: string) => (captchaToken = v)"
          @error="captchaToken = null"
        />
        <p v-if="submitError" class="error-note" role="alert">{{ submitError }}</p>
        <NSpace vertical>
          <NButton
            type="primary"
            block
            attr-type="submit"
            :loading="submitting"
          >
            {{ submitting ? t("login.submitting") : t("login.submit") }}
          </NButton>
          <NSpace justify="space-between">
            <NSpace>
              <NButton text size="small" @click="router.push('/register')">
                {{ t("login.toRegister") }}
              </NButton>
              <NButton
                text
                size="small"
                @click="router.push('/forget-password')"
              >
                {{ t("login.toForget") }}
              </NButton>
            </NSpace>
            <NButton text size="small" :aria-label="t(theme.dark ? 'workspace.lightTheme' : 'workspace.darkTheme')" @click="theme.toggle">
              {{ theme.dark ? "☀︎" : "☾" }}
            </NButton>
          </NSpace>
        </NSpace>
      </NForm>
    </NCard>
  </div>
</template>

<style scoped>
.login-shell {
  width: 100%;
}

.login-card {
  width: 100%;
  max-width: 420px;
  border-radius: 18px;

}

.login-head {
  text-align: center;
}

.brand-logo {
  margin: 0 auto 8px;
  display: block;
}

.brand {
  margin: 0 0 4px;
  letter-spacing: 0.04em;
}
</style>
