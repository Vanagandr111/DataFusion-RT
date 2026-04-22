from __future__ import annotations

from tkinter import ttk
from tkinter.scrolledtext import ScrolledText


def build_right_panel(app) -> None:
    app.right_panel.grid_propagate(False)
    app.right_panel.grid_rowconfigure(7, weight=1)  # log_text растягивается
    ttk.Label(
        app.right_panel, text="Лог и диагностика", style="CardTitle.TLabel"
    ).grid(row=0, column=0, sticky="w")
    ttk.Label(
        app.right_panel,
        textvariable=app.diag_ports_var,
        style="CardText.TLabel",
        wraplength=int(360 * app.ui_scale),
    ).grid(row=1, column=0, sticky="w", pady=(app._pad_y(6), 0))
    ttk.Label(
        app.right_panel,
        textvariable=app.diag_last_sample_var,
        style="CardText.TLabel",
        wraplength=int(360 * app.ui_scale),
    ).grid(row=2, column=0, sticky="w", pady=(app._pad_y(6), 0))
    ttk.Label(
        app.right_panel,
        textvariable=app.diag_last_time_var,
        style="CardText.TLabel",
    ).grid(row=3, column=0, sticky="w", pady=(app._pad_y(6), 0))
    ttk.Label(
        app.right_panel,
        textvariable=app.diag_status_var,
        style="CardText.TLabel",
        wraplength=int(360 * app.ui_scale),
    ).grid(row=4, column=0, sticky="w", pady=(app._pad_y(6), app._pad_y(4)))

    # Чекбокс логирования сырых данных устройств
    import tkinter as tk
    app.log_raw_data_var = tk.BooleanVar(value=app.config_data.app.log_device_raw_data)

    def on_log_raw_data_toggle():
        app.config_data.app.log_device_raw_data = app.log_raw_data_var.get()
        from app.config import save_config
        save_config(app.config_data, app.config_path)
        # Перезапуск acquisition для применения настройки
        if hasattr(app, 'controller') and app.controller:
            app.controller.stop()
            from app.devices.runtime.factories import create_furnace_reader, create_scale_reader
            app.controller.furnace_reader = create_furnace_reader(app.config_data, app.logger)
            app.controller.scale_reader = create_scale_reader(app.config_data, app.logger)
            if app.controller.running:
                app.controller.start()

    app.log_raw_data_var.trace_add("write", lambda *_: on_log_raw_data_toggle())

    ttk.Checkbutton(
        app.right_panel,
        text="Логировать сырые данные Modbus",
        variable=app.log_raw_data_var,
        style="Card.TCheckbutton"
    ).grid(row=5, column=0, sticky="w", pady=0)

    log_actions = ttk.Frame(app.right_panel, style="Card.TFrame")
    log_actions.grid(row=6, column=0, sticky="ew", pady=0)
    log_actions.grid_columnconfigure(0, weight=1)
    log_actions.grid_columnconfigure(1, weight=1)
    ttk.Button(
        log_actions,
        text="Сохранить TXT",
        style="Soft.TButton",
        command=app.save_runtime_log,
    ).grid(row=0, column=0, sticky="ew", padx=(0, app._pad_x(6)))
    ttk.Button(
        log_actions,
        text="Папка журналов",
        style="Soft.TButton",
        command=app.open_logs_folder,
    ).grid(row=0, column=1, sticky="ew", padx=(app._pad_x(6), 0))

    app.log_text = ScrolledText(
        app.right_panel,
        wrap="word",
        relief="flat",
    )
    app.log_text.grid(row=7, column=0, sticky="nsew")
    app.log_text.insert("end", "Журнал готов.\n")
    app.log_text.configure(state="disabled")
