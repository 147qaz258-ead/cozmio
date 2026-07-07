import nextVitals from "eslint-config-next/core-web-vitals";
import nextTypescript from "eslint-config-next/typescript";

const eslintConfig = [
  {
    ignores: [
      ".next/**",
      ".serena/**",
      ".visual-checks/**",
      ".wrangler/**",
      "api/**",
      "api/dist/**",
      "api/node_modules/**",
      "convert.js",
      "dist/**",
      "node_modules/**",
      "out/**",
      "content/**",
      "functions/**",
      "start_next.js",
      "*.log",
      "*.txt",
    ],
  },
  ...nextVitals,
  ...nextTypescript,
  {
    rules: {
      "@typescript-eslint/no-explicit-any": "warn",
      "@typescript-eslint/no-require-imports": "warn",
      "react-hooks/immutability": "warn",
      "react-hooks/set-state-in-effect": "warn",
    },
  },
];

export default eslintConfig;
