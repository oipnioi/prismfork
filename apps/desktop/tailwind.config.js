/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{vue,js,ts,jsx,tsx}'],
  theme: {
    extend: {
      colors: {
        obsidian: '#0b0d12',
        surface: '#131620',
        borderline: '#252b3d',
        emeraldAccent: '#34d399',
        emeraldCore: '#10b981',
      },
    },
  },
  plugins: [],
}
