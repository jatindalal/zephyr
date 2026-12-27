# Zephyr

A notes app that feels like a breeze

## Intial Instructions
- Use Rust for frontend and backend
- backend should be a sqlite database
- end product should be a statically linked binary for mac, windows and linux (android, ios support needs to be discussed)
- use gpui library for frontend
- use sqlite rust bindings for backend
- code base should be self documenting with minimal comments (only when necessary) and human readable and modifiable
- codebase should be minimal but functional
  - create helpers only when they really need to be reused
  - too much functions actually hurt readablity and performance (agreed that on a level that isn't valid nowadays but still)
- ensure proper formatting of each and every file such that opening up in a raw editor should not pose a problem to humans
- ensure good code practices with use of rust language constructs like enums and other features when necessary
- create a mcp server implementation that can be used to link the app with an agent
- discuss ideas regarding multi platform sync and mobile support

## Comments after c2670bdcc5456a0e3fdafb5a4e69d14642db5ebf
- cursor doesn't appear until i start writing something both in the header and notes section
- need markdown renderer, just like inkdrop
- user should be able to toggle between a view that gives markdown render in half split, or complete editor or complete preview
- Overall UI is really nice, i like the clean look, need a dark mode as well though and the ability to add custom themes through configuration
- need vim mode inside the editor, just like my keybindings for neovim, present in github.com/jatindalal/nvim, i am looking to be able to navigate the entire app using vim keybinds and the bindings should be configurable
- needs support for tags and notebooks

## Comments after 9bfcd5925ea8337e632b78684414f64ab940f218
- in vim mode, ctrl + w to delete a word and ctrl + c to change to normal mode does not work, i need them
- basically emulate a proper vim mode just like zed editor does or vscode vim extension
- i should be able to switch view to notes using my bindings in neovim config, which are ctrl + hjkl
- should be able to move using hjkl to move up and down in notes view
- read my neovim config to get a sense of the keybinds i would like to use
- ui looks good but there should be a filter to search by tag or date or randome keyboard
- there should be a settings button near theme light or vim: on to go change settings
- the notes list view should be resizable
- the view should be responsive, if the width is too low, maybe move to mobile ui or something similar

## Comments after ae91b89754461b6e59b3bb19dea1ff67607b9f27
- need syntax highlighting in the  editor for raw markdown
- i have a raspberry pi, and it is guaranteed that any device that i will run this notes app will be able to 
  connect to it and can ping it using `ping raspi`, using tailscale
- i want the pi to host a server that will help in syncing the notes between the instances
- the clients will have a small icon that will tell if the notes are synced or not, if it is green, the notes are synced
  and grey for not (icon should be subtle and out of the way of the user)
- i think would be helpful is to have a web app instead of a mobile app, make it good so that i can just use safari
  and don't have to deal with mobile deployment
