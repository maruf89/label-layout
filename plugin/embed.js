// Label Layout plugin: helper for the host application's PAGES (plain script, no build step).
// Shows the plugin in a frame and reports what happens in it. Get the one-time `url` from your
// backend (client.openJob / client.openScreens); never put the API key in a page.
//
//   <script src="embed.js"></script>
//   const view = LabelLayout.mount(document.getElementById('labels'), url, {
//     onExported: ({ file, pages, labels, fillers, job }) => { /* the user exported a PDF */ },
//   })
//   view.destroy()
(function () {
  function mount(container, url, handlers) {
    handlers = handlers || {}
    var frame = document.createElement('iframe')
    frame.src = url
    frame.title = 'Label Layout'
    frame.style.cssText = 'width:100%;height:100%;min-height:720px;border:0'
    frame.allow = 'clipboard-write'
    var origin = new URL(url, location.href).origin
    function onMessage(e) {
      // only our own frame, from the plugin's origin
      if (e.source !== frame.contentWindow || e.origin !== origin) return
      var d = e.data
      if (!d || d.source !== 'label-layout') return
      if (d.type === 'exported' && handlers.onExported) handlers.onExported({ file: d.file, pages: d.pages, labels: d.labels, fillers: d.fillers, job: d.job })
    }
    window.addEventListener('message', onMessage)
    container.replaceChildren(frame)
    return { frame: frame, destroy: function () { window.removeEventListener('message', onMessage); frame.remove() } }
  }
  window.LabelLayout = { mount: mount }
})()
