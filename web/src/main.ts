import { createApp } from "vue";

import App from "./App.vue";
import "element-plus/es/components/cascader/style/css";
import "element-plus/es/components/select/style/css";
import "element-plus/es/components/button/style/css";
import "element-plus/es/components/input/style/css";
import "element-plus/theme-chalk/dark/css-vars.css";
import "./style.css";
import { connectBackend } from "./stores";

createApp(App).mount("#app");
connectBackend();
